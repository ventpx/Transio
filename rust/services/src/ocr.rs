//! Off-device OCR. Call only after the user has selected a remote engine.
//! Input file metadata and filenames are never part of the upload.
use crate::{ServiceError, client, official::rejected, request_json};
use base64::{Engine, engine::general_purpose::STANDARD};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, codecs::jpeg::JpegEncoder};
use serde_json::Value;
use std::{io::Cursor, path::Path};

type Result<T> = std::result::Result<T, ServiceError>;

struct EncodedImage {
    mime: &'static str,
    data: String,
}

impl EncodedImage {
    fn data_url(self) -> String {
        format!("data:{};base64,{}", self.mime, self.data)
    }
}

/// Decode and re-encode pixels, dropping EXIF (such as GPS coordinates) and
/// any unrelated content appended to the file. Keep OCR work off the UI thread.
async fn encode(path: &Path, max_bytes: usize) -> Result<EncodedImage> {
    let path = path.to_owned();
    tokio::task::spawn_blocking(move || {
        let invalid = || ServiceError::Invalid("Could not decode the OCR image.");
        let large = || ServiceError::Invalid("The image is too large for the OCR service.");
        if !path.is_file() {
            return Err(invalid());
        }
        let mut reader = ImageReader::open(&path)
            .and_then(|reader| reader.with_guessed_format())
            .map_err(|_| invalid())?;
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(128 * 1024 * 1024);
        limits.max_image_width = Some(16384);
        limits.max_image_height = Some(16384);
        reader.limits(limits);
        let mut decoder = reader.into_decoder().map_err(|_| invalid())?;
        if decoder.total_bytes() > 128 * 1024 * 1024 {
            return Err(large());
        }
        let orientation = decoder.orientation().map_err(|_| invalid())?;
        let mut image = DynamicImage::from_decoder(decoder).map_err(|_| invalid())?;
        image.apply_orientation(orientation);
        let mut data = Vec::new();
        image
            .write_to(&mut Cursor::new(&mut data), ImageFormat::Png)
            .map_err(|_| invalid())?;
        let mime = if data.len() <= max_bytes {
            "image/png"
        } else {
            data.clear();
            JpegEncoder::new_with_quality(&mut data, 94)
                .encode_image(&DynamicImage::ImageRgb8(image.into_rgb8()))
                .map_err(|_| invalid())?;
            if data.len() > max_bytes {
                return Err(large());
            }
            "image/jpeg"
        };
        Ok(EncodedImage {
            mime,
            data: STANDARD.encode(data),
        })
    })
    .await
    .map_err(|_| ServiceError::Invalid("Image encoding failed."))?
}

#[derive(Debug)]
pub struct YoudaoOcr {
    pub text: String,
    pub translation: String,
    pub source: String,
    pub target: String,
}

fn parse(response: &Value) -> Result<YoudaoOcr> {
    let code = response
        .get("errorCode")
        .or_else(|| response.get("code"))
        .ok_or(ServiceError::Response)?;
    if code != "0" && code != 0 {
        return Err(rejected(code));
    }
    let language = |key: &str| {
        let code = response[key].as_str().ok_or(ServiceError::Response)?;
        Ok(match code {
            "zh-CHS" => "zh-CN",
            "zh-CHT" => "zh-TW",
            "pt" => "pt-PT",
            other => other,
        }
        .to_owned())
    };
    let regions = response["resRegions"]
        .as_array()
        .or_else(|| response["lines"].as_array())
        .ok_or(ServiceError::Response)?;
    let lines = |key: &str| {
        regions
            .iter()
            .map(|line| line[key].as_str().ok_or(ServiceError::Response))
            .collect::<Result<Vec<_>>>()
            .map(|parts| parts.join("\n"))
    };
    let text = lines("context")?;
    if text.trim().is_empty() {
        return Err(ServiceError::Invalid(
            "No text was recognized in this image.",
        ));
    }
    Ok(YoudaoOcr {
        source: language("lanFrom")?,
        target: language("lanTo")?,
        text,
        translation: lines("tranContent")?,
    })
}

/// Original YoudaoService+OCR endpoint. Do not use stored browser cookies or
/// retry with a different account when the public endpoint rejects a request.
pub async fn youdao_ocr(path: &Path) -> Result<YoudaoOcr> {
    let url = encode(path, 10 * 1024 * 1024).await?.data_url();
    let request = client()?
        .post("https://aidemo.youdao.com/ocrtransapi1")
        .header(reqwest::header::REFERER, "https://fanyi.youdao.com")
        .form(&[("imgBase", url)]);
    let response: Value = request_json(request).await?;
    if response["code"] == 401 || response["code"] == "401" {
        return Err(ServiceError::Invalid(
            "Youdao rejected anonymous OCR. Configure Youdao Cloud Image Translation or select local OCR.",
        ));
    }
    parse(&response)
}

/// Authenticated image translation (separately enabled in Youdao Cloud).
/// See <https://ai.youdao.com/DOCSIRMA/html/trans/api/tpfy/index.html>.
pub async fn youdao_cloud_ocr(path: &Path, account: &str, key: &str) -> Result<YoudaoOcr> {
    let (account, key) = (account.trim(), key.trim());
    if account.is_empty() || key.is_empty() {
        return Err(ServiceError::Invalid(
            "Enter a Youdao Cloud App ID and secret for image translation.",
        ));
    }
    // 5 MiB maximum after base64 encoding, without a data: header.
    let image = encode(path, 5 * 1024 * 1024 / 4 * 3).await?;
    let salt = uuid::Uuid::new_v4().to_string();
    let time = chrono::Utc::now().timestamp().to_string();
    let signature = crate::youdao::cloud_signature(account, key, &image.data, &salt, &time);
    let request = client()?
        .post("https://openapi.youdao.com/ocrtransapi/v2")
        .form(&[
            ("q", image.data.as_str()),
            ("type", "1"),
            ("from", "auto"),
            ("to", "auto"),
            ("appKey", account),
            ("salt", &salt),
            ("curtime", &time),
            ("sign", &signature),
            ("signType", "v3"),
            ("docType", "json"),
            ("render", "0"),
        ]);
    parse(&request_json(request).await?)
}

/// Submit one transcription request to the explicitly selected vision model.
/// Unsupported providers are rejected without dispatch to any other engine.
pub async fn vision_ocr(provider: &crate::Provider, path: &Path, source: &str) -> Result<String> {
    let source = if source == "auto" {
        "auto"
    } else {
        let name = crate::languages::language_name(source)
            .ok_or(ServiceError::Invalid("Unknown source language."))?;
        crate::prompt_name(name)
    };
    let (url, model, key) = match provider {
        crate::Provider::OpenAi {
            endpoint,
            model,
            api_key,
        } => (
            crate::endpoint_url(endpoint)?,
            model,
            Some(api_key.as_str()),
        ),
        crate::Provider::Ollama { base_url, model } => {
            (crate::ollama_endpoint(base_url)?, model, None)
        }
        _ => {
            return Err(ServiceError::Invalid(
                "Select an OpenAI-compatible vision model or Ollama for OCR.",
            ));
        }
    };
    let image = encode(path, 10 * 1024 * 1024).await?;
    let message = serde_json::json!({
        "role":"user","content":[
            {"type":"text","text":crate::prompts::vision_prompt(source)},
            {"type":"image_url","image_url":{"url":image.data_url()}}
        ]
    });
    let request = crate::chat_request(&client()?, url, model, key, vec![message], true)?;
    let stream = crate::open_chat_stream(request).await?;
    Ok(crate::stream::collect(stream, |_| {})
        .await?
        .text
        .trim()
        .to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn preserves_recognized_order_and_rejects_incomplete_fields() {
        for regions in ["lines", "resRegions"] {
            let mut response = json!({
                "errorCode":"0", "lanFrom":"en","lanTo":"zh-CHS",
                regions:[
                    {"context":"Book","tranContent":"书"},
                    {"context":"Page","tranContent":"页"}
                ]
            });
            let result = parse(&response).unwrap();
            assert_eq!((&*result.source, &*result.target), ("en", "zh-CN"));
            assert_eq!(result.text, "Book\nPage");
            assert_eq!(result.translation, "书\n页");
            response[regions][0]["context"] = Value::Null;
            assert!(parse(&response).is_err());
            response[regions] = json!([]);
            assert!(parse(&response).is_err());
        }
        assert!(
            matches!(parse(&json!({"code":401})),Err(ServiceError::Rejected(code)) if code=="401")
        );
    }

    #[tokio::test]
    async fn encoded_image_omits_unrelated_bytes_and_enforces_size_limit() {
        let mut png = Cursor::new(Vec::new());
        DynamicImage::new_rgb8(48, 48)
            .write_to(&mut png, ImageFormat::Png)
            .unwrap();
        let original = png.into_inner();
        let mut input = original.clone();
        input.extend_from_slice(b"unrelated private file contents");
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), input).unwrap();
        let image = encode(file.path(), 4096).await.unwrap();
        assert_eq!(image.mime, "image/png");
        assert_eq!(STANDARD.decode(&image.data).unwrap(), original);
        assert!(encode(file.path(), 1).await.is_err());
        assert!(
            vision_ocr(&crate::Provider::Google, file.path(), "en")
                .await
                .is_err()
        );
        assert!(youdao_cloud_ocr(file.path(), "", "").await.is_err());
    }

    fn fixture() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../platform/tests/fixtures/english.png")
    }

    fn verify(text: &str) {
        let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            normalized.to_lowercase().contains("easy dictionary"),
            "{normalized}"
        );
    }

    #[tokio::test]
    #[ignore = "submits a generated English test image to the public Youdao OCR endpoint"]
    async fn live_public_ocr() {
        verify(&youdao_ocr(&fixture()).await.unwrap().text);
    }

    #[tokio::test]
    #[ignore = "requires explicitly provided Youdao Cloud image translation credentials"]
    async fn live_cloud_ocr() {
        let account = std::env::var("EASYDICT_TEST_YOUDAO_ID").unwrap();
        let key = std::env::var("EASYDICT_TEST_YOUDAO_SECRET").unwrap();
        verify(
            &youdao_cloud_ocr(&fixture(), &account, &key)
                .await
                .unwrap()
                .text,
        );
    }

    #[tokio::test]
    #[ignore = "requires a running local Ollama vision model"]
    async fn live_vision_ocr() {
        let provider = crate::Provider::Ollama {
            base_url: std::env::var("EASYDICT_TEST_OLLAMA_URL").unwrap(),
            model: std::env::var("EASYDICT_TEST_VISION_MODEL").unwrap(),
        };
        verify(&vision_ocr(&provider, &fixture(), "en").await.unwrap());
    }

    #[tokio::test]
    #[ignore = "requires an explicitly configured OpenAI-compatible vision endpoint"]
    async fn live_openai_ocr() {
        let provider = crate::Provider::OpenAi {
            endpoint: std::env::var("EASYDICT_TEST_VISION_URL").unwrap(),
            model: std::env::var("EASYDICT_TEST_VISION_MODEL").unwrap(),
            api_key: std::env::var("EASYDICT_TEST_VISION_KEY").unwrap(),
        };
        verify(&vision_ocr(&provider, &fixture(), "en").await.unwrap());
    }
}
