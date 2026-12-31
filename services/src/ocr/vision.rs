//! Use only the chosen service, even if it rejects the image. Never display
//! upstream error bodies, which can echo credentials or the uploaded data.
use super::{EncodedImage, Result, encode};
use crate::{Provider, ServiceError, catalog::Api};
use futures_util::StreamExt;
use reqwest::{RequestBuilder, StatusCode, Url};
use serde_json::{Value, json};

enum Transport<'a> {
    Chat(Url, Option<&'a str>),
    Claude(&'a str),
}

fn connection(provider: &Provider) -> Result<(Transport<'_>, &str)> {
    let endpoint = |_| ServiceError::InvalidOcrEndpoint;
    let auth = |key: &str, required: bool| {
        if required && key.trim().is_empty() {
            Err(ServiceError::MissingOcrKey)
        } else {
            Ok(())
        }
    };
    let (transport, model) = match provider {
        Provider::OpenAi {
            endpoint: address,
            model,
            api_key,
        } => {
            let url = crate::endpoint_url(address).map_err(endpoint)?;
            auth(api_key, url.host_str() == Some("api.openai.com"))?;
            (Transport::Chat(url, Some(api_key.trim())), model)
        }
        Provider::Ollama { base_url, model } => (
            Transport::Chat(crate::ollama_endpoint(base_url).map_err(endpoint)?, None),
            model,
        ),
        Provider::Named {
            profile,
            model,
            account,
            key,
        } => {
            let transport = match profile.api {
                Api::Chat(fixed) => {
                    let url = crate::chat_endpoint(fixed, account).map_err(endpoint)?;
                    auth(
                        key,
                        profile.needs_key || url.host_str() == Some("api.openai.com"),
                    )?;
                    Transport::Chat(url, Some(key.trim()))
                }
                Api::Claude => {
                    auth(key, true)?;
                    Transport::Claude(key.trim())
                }
                _ => return Err(ServiceError::UnsupportedImage),
            };
            (transport, model)
        }
        _ => return Err(ServiceError::UnsupportedImage),
    };
    if model.trim().is_empty() {
        return Err(ServiceError::MissingOcrModel);
    }
    Ok((transport, model.trim()))
}

/// Check the configuration without making a request or reading an image.
pub fn validate_vision(provider: &Provider) -> Result<()> {
    connection(provider).map(|_| ())
}

fn request(
    transport: Transport<'_>,
    model: &str,
    image: EncodedImage,
    prompt: &str,
) -> Result<RequestBuilder> {
    let client = crate::client()?;
    match transport {
        Transport::Chat(url, key) => {
            let mut message = json!({"role":"user","content":[
                {"type":"text","text":prompt},
                {"type":"image_url","image_url":{}}
            ]});
            message["content"][1]["image_url"]["url"] = Value::String(image.data_url());
            crate::chat_request(&client, url, model, key, vec![message], true)
        }
        Transport::Claude(key) => {
            let mut message = json!({"role":"user","content":[{"type":"image","source":{
                "type":"base64","media_type":image.mime
            }}]});
            message["content"][0]["source"]["data"] = Value::String(image.data);
            crate::official::claude_request(
                &client,
                key,
                model,
                vec![json!({"role":"system","content":prompt}), message],
                true,
            )
        }
    }
}

fn rejection(status: StatusCode, body: &str) -> ServiceError {
    let fallback = if status.is_success() {
        ServiceError::Response
    } else {
        ServiceError::Status(status)
    };
    if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
        return fallback;
    }
    let lower = body.to_lowercase();
    if status == StatusCode::PAYMENT_REQUIRED
        || [
            "insufficient_quota",
            "insufficient_balance",
            "insufficient balance",
            "insufficient credit",
            "余额不足",
        ]
        .iter()
        .any(|v| lower.contains(v))
    {
        return ServiceError::OcrCredit;
    }
    // A generic 400, a bad image or an unknown model are not evidence that
    // the chosen model lacks vision. Only classify explicit modality errors.
    let image = [
        "image",
        "vision",
        "multimodal",
        "图片",
        "图像",
        "视觉",
        "多模态",
    ]
    .iter()
    .any(|v| lower.contains(v));
    let unsupported = [
        "does not support",
        "doesn't support",
        "not supported",
        "unsupported",
        "not support",
        "not capable",
        "not multimodal",
        "not a vision model",
        "cannot process",
        "not allowed",
        "does not accept",
        "only supports text",
        "only supported by",
        "only supported for",
        "不支持",
    ]
    .iter()
    .any(|v| lower.contains(v));
    let format = [
        "format",
        "mime",
        "unsupported_image_type",
        "image size",
        "图片格式",
        "图像格式",
    ]
    .iter()
    .any(|v| lower.contains(v));
    if !format
        && ((image && unsupported)
            || lower.contains("text-only model")
            || lower.contains("only supports text")
            || lower.contains("仅支持文本"))
    {
        return ServiceError::UnsupportedImage;
    }
    fallback
}

async fn read_text(mut response: reqwest::Response) -> Result<String> {
    let status = response.status();
    let json_response = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|h| h.to_str().ok())
        .is_some_and(|t| t.contains("application/json"));
    if !status.is_success() || json_response {
        let mut data = Vec::new();
        let max = if status.is_success() {
            4 * 1024 * 1024
        } else {
            16 * 1024
        };
        while let Some(chunk) = response.chunk().await.map_err(crate::http_error)? {
            if data.len() + chunk.len() > max {
                if status.is_success() {
                    return Err(ServiceError::Response);
                }
                break;
            }
            data.extend_from_slice(&chunk);
        }
        if !status.is_success() {
            return Err(rejection(status, &String::from_utf8_lossy(&data)));
        }
        // Some compatible servers always return a single JSON response.
        let body: Value = serde_json::from_slice(&data).map_err(|_| ServiceError::Response)?;
        if !body["error"].is_null() {
            return Err(rejection(status, &body["error"].to_string()));
        }
        let text = if let Some(blocks) = body["content"].as_array() {
            blocks
                .iter()
                .filter(|v| v["type"] == "text")
                .filter_map(|v| v["text"].as_str())
                .collect()
        } else {
            body["choices"][0]["message"]["content"]
                .as_str()
                .ok_or(ServiceError::Response)?
                .to_owned()
        };
        return Ok(text);
    }
    let stream = crate::stream::decode_stream(response)?.map(move |event| match event? {
        crate::ChatEvent::Error { raw } => Err(rejection(status, &raw)),
        other => Ok(other),
    });
    Ok(crate::stream::collect(Box::pin(stream), |_| {}).await?.text)
}

pub async fn vision_ocr(
    provider: &Provider,
    path: &std::path::Path,
    source: &str,
) -> Result<String> {
    let (transport, model) = connection(provider)?;
    let language = if source == "auto" {
        "auto"
    } else {
        crate::prompt_name(
            crate::languages::language_name(source)
                .ok_or(ServiceError::Invalid("Unknown source language."))?,
        )
    };
    let limit = if matches!(transport, Transport::Claude(_)) {
        5
    } else {
        10
    };
    let image = encode(path, limit * 1024 * 1024).await?;
    let prompt = crate::prompts::vision_prompt(language);
    let response = request(transport, model, image, &prompt)?
        .send()
        .await
        .map_err(crate::http_error)?;
    let text = read_text(response).await?;
    if text.trim().is_empty() {
        return Err(ServiceError::NoTranslation);
    }
    Ok(text.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(id: &str) -> crate::ServiceProfile {
        *crate::PROFILES.iter().find(|p| p.id == id).unwrap()
    }

    #[tokio::test]
    async fn named_services_send_images_with_their_own_auth_and_model() {
        for p in crate::PROFILES
            .iter()
            .filter(|p| p.accepts_image_requests())
        {
            let provider = p.provider("vision-fixture", "https://example.org/v1", "test-secret");
            let (transport, model) = connection(&provider).unwrap();
            let image = EncodedImage {
                mime: "image/png",
                data: "aW1n".into(),
            };
            let req = request(transport, model, image, "Transcribe")
                .unwrap()
                .build()
                .unwrap();
            let body: Value =
                serde_json::from_slice(req.body().unwrap().as_bytes().unwrap()).unwrap();
            assert_eq!(body["model"], "vision-fixture");
            assert!(!body.to_string().contains("test-secret"));
            let content = &body["messages"][0]["content"];
            if p.id == "Claude" {
                assert_eq!(req.headers()["x-api-key"], "test-secret");
                assert_eq!(content[0]["source"]["data"], "aW1n");
                assert_eq!(body["system"], "Transcribe");
            } else {
                assert_eq!(req.headers()["authorization"], "Bearer test-secret");
                assert_eq!(content[1]["image_url"]["url"], "data:image/png;base64,aW1n");
                assert_eq!(content[0]["text"], "Transcribe");
            }
        }
        let mimo = profile("MiMo").provider("", "", "key");
        let (Transport::Chat(url, _), model) = connection(&mimo).unwrap() else {
            panic!()
        };
        assert_eq!(
            url.as_str(),
            "https://api.xiaomimimo.com/v1/chat/completions"
        );
        assert_eq!(model, "mimo-v2.6-flash");
    }

    #[test]
    fn credentials_and_urls_are_checked_before_acquiring_an_image() {
        assert!(matches!(
            validate_vision(&profile("DeepSeek").provider("", "", "")),
            Err(ServiceError::MissingOcrKey)
        ));
        assert!(matches!(
            validate_vision(&profile("CustomModel").provider("", "https://example.org", "")),
            Err(ServiceError::MissingOcrModel)
        ));
        for url in ["file:///tmp", "https://u:p@example.org", ""] {
            assert!(matches!(
                validate_vision(&profile("CustomModel").provider("test", url, "")),
                Err(ServiceError::InvalidOcrEndpoint)
            ));
        }
        for url in [
            "http://localhost:1234",
            "http://localhost:1234/v1/",
            "http://localhost:1234/v1/chat/completions",
        ] {
            let provider = profile("CustomModel").provider("test", url, "");
            let (Transport::Chat(resolved, _), _) = connection(&provider).unwrap() else {
                panic!()
            };
            assert_eq!(
                resolved.as_str(),
                "http://localhost:1234/v1/chat/completions"
            );
        }
    }

    #[test]
    fn distinguish_model_capability_from_image_format_and_credentials() {
        for message in [
            "This model does not support image input",
            "image_url is only supported by certain models",
            "该模型不支持多模态输入",
            "unsupported_image_input",
        ] {
            assert!(matches!(
                rejection(StatusCode::BAD_REQUEST, message),
                ServiceError::UnsupportedImage
            ));
        }
        for message in [
            "Unsupported image format",
            "unknown model",
            "image is too large",
        ] {
            assert!(matches!(
                rejection(StatusCode::BAD_REQUEST, message),
                ServiceError::Status(StatusCode::BAD_REQUEST)
            ));
        }
        assert!(matches!(
            rejection(StatusCode::UNAUTHORIZED, "unsupported image"),
            ServiceError::Status(StatusCode::UNAUTHORIZED)
        ));
        assert!(matches!(
            rejection(StatusCode::TOO_MANY_REQUESTS, "insufficient_quota"),
            ServiceError::OcrCredit
        ));
    }
}
