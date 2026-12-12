//! YoudaoService+Translate.swift's two-request web client. The handshake
//! supplies per-session response parameters. No persistent browser cookies
//! or credentials from another process are used.
use super::*;
use aes::cipher::{BlockDecryptMut, KeyIvInit, block_padding::Pkcs7};
use base64::{
    Engine,
    engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD},
};

#[derive(Deserialize)]
struct Handshake {
    data: Session,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Session {
    secret_key: String,
    aes_key: String,
    aes_iv: String,
}

fn params<'a>(
    key_id: &'a str,
    timestamp: &'a str,
    signature: &'a str,
) -> [(&'static str, &'a str); 9] {
    [
        ("client", "fanyideskweb"),
        ("product", "webfanyi"),
        ("appVersion", "1.0.0"),
        ("vendor", "web"),
        ("pointParam", "client,mysticTime,product"),
        ("keyfrom", "fanyi.web"),
        ("keyid", key_id),
        ("sign", signature),
        ("mysticTime", timestamp),
    ]
}

fn signed_timestamp(key: &str) -> (String, String) {
    let time = chrono::Utc::now().timestamp_millis().to_string();
    let digest = md5::compute(format!(
        "client=fanyideskweb&mysticTime={time}&product=webfanyi&key={key}"
    ));
    (time, format!("{digest:x}"))
}

fn tag(code: &str) -> Result<&str, ServiceError> {
    match code {
        "auto" | "zh-CN" | "zh-TW" | "en" | "ja" | "ko" | "fr" | "es" | "pt-PT" | "pt" | "it"
        | "de" | "ru" | "ar" | "th" | "nl" | "id" | "vi" => super::cloud_tag(code),
        _ => Err(ServiceError::Invalid(
            "Youdao Web does not support this language pair.",
        )),
    }
}

pub(super) async fn translate(
    client: &Client,
    text: &str,
    source: &str,
    target: &str,
) -> Result<String, ServiceError> {
    let (from, to) = (tag(source)?, tag(target)?);
    let (time, signature) = signed_timestamp("asdjnjfenknafdfsdfsd");
    let request = |r: reqwest::RequestBuilder| {
        r.header(reqwest::header::REFERER, "https://fanyi.youdao.com")
            .timeout(Duration::from_secs(12))
    };
    let handshake: Handshake = request_json(
        request(client.get("https://dict.youdao.com/webtranslate/key")).query(&params(
            "webfanyi-key-getter",
            &time,
            &signature,
        )),
    )
    .await?;
    let session = handshake.data;
    let (time, signature) = signed_timestamp(&session.secret_key);
    let mut body = params("webfanyi", &time, &signature).to_vec();
    body.extend([
        ("i", text),
        ("from", from),
        ("to", to),
        ("dictResult", "false"),
    ]);
    let response = request(client.post("https://dict.youdao.com/webtranslate"))
        .form(&body)
        .send()
        .await
        .map_err(crate::http_error)?;
    if !response.status().is_success() {
        return Err(ServiceError::Status(response.status()));
    }
    let payload = response.bytes().await.map_err(crate::http_error)?;
    decode(&payload, &session)
}

fn decode(data: &[u8], session: &Session) -> Result<String, ServiceError> {
    let mut bytes = URL_SAFE
        .decode(data)
        .or_else(|_| URL_SAFE_NO_PAD.decode(data))
        .map_err(|_| ServiceError::Response)?;
    let key = md5::compute(session.aes_key.as_bytes()).0;
    let iv = md5::compute(session.aes_iv.as_bytes()).0;
    let plain = cbc::Decryptor::<aes::Aes128>::new(&key.into(), &iv.into())
        .decrypt_padded_mut::<Pkcs7>(&mut bytes)
        .map_err(|_| ServiceError::Response)?;
    let object: Value = serde_json::from_slice(plain).map_err(|_| ServiceError::Response)?;
    match object["code"].as_i64() {
        Some(0) => {}
        Some(code) => return Err(ServiceError::Rejected(code.to_string())),
        None => return Err(ServiceError::Response),
    }
    let mut result = String::new();
    for group in object["translateResult"]
        .as_array()
        .ok_or(ServiceError::Response)?
    {
        for segment in group.as_array().ok_or(ServiceError::Response)? {
            result.push_str(segment["tgt"].as_str().ok_or(ServiceError::Response)?);
        }
    }
    if result.trim().is_empty() {
        Err(ServiceError::NoTranslation)
    } else {
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    #[ignore = "Calls the live Youdao web translation service"]
    async fn live_youdao_web_translates_words_and_sentences() {
        let c = crate::client().unwrap();
        for word in ["dictionary", "I like reading books."] {
            let result = super::translate(&c, word, "en", "zh-CN").await.unwrap();
            assert!(
                result.contains(if word == "dictionary" { "典" } else { "书" }),
                "{result}"
            );
        }
    }
}
