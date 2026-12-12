//! Sign the exact on-wire payload of the two cloud machine translation APIs.
mod volcano;
use super::{ServiceError, request_json, tags};
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::{SecondsFormat, Utc};
use hmac::{Hmac, Mac};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::Client;
use serde_json::{Value, json};
use sha1::Sha1;
use std::collections::BTreeMap;
use std::time::Duration;

type Result<T> = std::result::Result<T, ServiceError>;
const UNSUPPORTED: ServiceError =
    ServiceError::Invalid("This language pair is unsupported by the selected provider.");
const RPC_ESCAPE: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

fn rpc_signature(params: &BTreeMap<&str, &str>, secret: &str) -> Result<String> {
    let query = params
        .iter()
        .map(|(key, value)| {
            format!(
                "{}={}",
                utf8_percent_encode(key, RPC_ESCAPE),
                utf8_percent_encode(value, RPC_ESCAPE)
            )
        })
        .collect::<Vec<_>>()
        .join("&");
    let mut mac = Hmac::<Sha1>::new_from_slice(format!("{secret}&").as_bytes())
        .map_err(|_| ServiceError::Invalid("Invalid access key."))?;
    mac.update(format!("POST&%2F&{}", utf8_percent_encode(&query, RPC_ESCAPE)).as_bytes());
    Ok(STANDARD.encode(mac.finalize().into_bytes()))
}

pub(super) async fn alibaba(
    client: &Client,
    account: &str,
    key: &str,
    text: &str,
    source: &str,
    target: &str,
) -> Result<String> {
    let chinese = |tag: &str| matches!(tag, "zh-CN" | "zh-TW");
    if source == "mn" && !chinese(target) || target == "mn" && !chinese(source) {
        return Err(UNSUPPORTED);
    }
    let mut from = tags::alibaba(source).ok_or(UNSUPPORTED)?;
    let mut to = tags::alibaba(target).ok_or(UNSUPPORTED)?;
    if chinese(source) && chinese(target) {
        if source == "zh-TW" {
            from = "zh-tw";
        }
        if target == "zh-TW" {
            to = "zh-tw";
        }
    }
    let date = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
    let nonce = uuid::Uuid::new_v4().to_string();
    let mut params = BTreeMap::from([
        ("FormatType", "text"),
        ("SourceLanguage", from),
        ("TargetLanguage", to),
        ("SourceText", text),
        ("Scene", "general"),
        ("Action", "TranslateGeneral"),
        ("Version", "2018-10-12"),
        ("Format", "JSON"),
        ("AccessKeyId", account),
        ("SignatureNonce", nonce.as_str()),
        ("Timestamp", date.as_str()),
        ("SignatureMethod", "HMAC-SHA1"),
        ("SignatureVersion", "1.0"),
    ]);
    let signature = rpc_signature(&params, key)?;
    params.insert("Signature", &signature);
    let response: Value = request_json(
        client
            .post("https://mt.aliyuncs.com")
            .form(&params)
            .timeout(Duration::from_secs(15)),
    )
    .await?;
    response
        .pointer("/Data/Translated")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| super::official::rejected(&response["Code"]))
}

const VOLC_HOST: &str = "translate.volcengineapi.com";

pub(super) async fn volcano(
    client: &Client,
    account: &str,
    key: &str,
    text: &str,
    source: &str,
    target: &str,
) -> Result<String> {
    if target == "ug" || source == "sk" || (source == "ug" && !matches!(target, "zh-CN" | "zh-TW"))
    {
        return Err(UNSUPPORTED);
    }
    let mut params =
        json!({"TextList": [text], "TargetLanguage":tags::volcano(target).ok_or(UNSUPPORTED)?});
    if source != "auto" {
        params["SourceLanguage"] = json!(tags::volcano(source).ok_or(UNSUPPORTED)?);
    }
    let body = serde_json::to_vec(&params).map_err(|_| ServiceError::Response)?;
    let date = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let headers = volcano::signing_headers(key, account, &date, VOLC_HOST, &body)
        .map_err(ServiceError::Invalid)?;
    let mut request = client.post(format!("https://{VOLC_HOST}/?{}", volcano::QUERY));
    for (name, value) in headers {
        request = request.header(name, value);
    }
    let response: Value = request_json(request.body(body).timeout(Duration::from_secs(15))).await?;
    response
        .pointer("/TranslationList/0/Translation")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| super::official::rejected(&response["ResponseMetadata"]["Error"]["Code"]))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rpc_signs_escaped_utf8_and_reserved_bytes() {
        let params = BTreeMap::from([("A", "所 A+?/"), ("Timestamp", "2000-01-01T01:02:03Z")]);
        assert_eq!(
            rpc_signature(&params, "example").unwrap(),
            "EyX4TbUXUumsV+CGR5Dhd05SeFY="
        );
    }
    #[test]
    fn volcano_signs_serialized_body_bytes() {
        let headers = volcano::signing_headers(
            "example",
            "id",
            "20261212T000102Z",
            VOLC_HOST,
            br#"{"TextList":["hello"]}"#,
        )
        .unwrap();
        assert!(headers[0].1.ends_with(
            "Signature=6c685f027025cda8ce493626646616b0a0f3d0b99f635585e3a83b334b5f7a8b"
        ));
    }
}
