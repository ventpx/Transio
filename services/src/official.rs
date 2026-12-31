//! Official account-backed translation APIs. Credentials come from the
//! selected service instance; provider errors never include the request body.
use crate::{ServiceError, request_json, tags};
use reqwest::Client;
use serde_json::{Value, json};
use std::time::Duration;

type Result<T> = std::result::Result<T, ServiceError>;

fn tag<T>(value: Option<T>) -> Result<T> {
    value.ok_or(ServiceError::Invalid(
        "This language is unsupported by the selected provider.",
    ))
}

pub(super) fn rejected(code: &Value) -> ServiceError {
    let code = code
        .as_str()
        .map(str::to_string)
        .or_else(|| code.as_i64().map(|n| n.to_string()));
    match code {
        Some(code)
            if code.len() <= 40
                && code
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_') =>
        {
            ServiceError::Rejected(code)
        }
        _ => ServiceError::Response,
    }
}

pub(super) fn claude_request(
    client: &Client,
    key: &str,
    model: &str,
    messages: Vec<Value>,
    stream: bool,
) -> Result<reqwest::RequestBuilder> {
    let (system, items) = messages.split_first().ok_or(ServiceError::Response)?;
    #[derive(serde::Serialize)]
    struct Chat<'a> {
        model: &'a str,
        stream: bool,
        max_tokens: u32,
        system: &'a Value,
        messages: &'a [Value],
    }
    Ok(client
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", key)
        .header("anthropic-version", "2023-06-01")
        .json(&Chat {
            model,
            stream,
            max_tokens: 32000,
            system: &system["content"],
            messages: items,
        }))
}

pub(super) async fn claude(
    client: &Client,
    key: &str,
    model: &str,
    messages: Vec<Value>,
) -> Result<String> {
    let response: Value =
        request_json(claude_request(client, key, model, messages, false)?).await?;
    let content = response["content"]
        .as_array()
        .ok_or(ServiceError::Response)?;
    Ok(content
        .iter()
        .filter(|block| block["type"] == "text")
        .filter_map(|block| block["text"].as_str())
        .collect())
}

pub(super) async fn baidu(
    client: &Client,
    app: &str,
    secret: &str,
    text: &str,
    from: &str,
    to: &str,
) -> Result<String> {
    let salt = uuid::Uuid::new_v4().to_string();
    let signature = format!("{:x}", md5::compute(format!("{app}{text}{salt}{secret}")));
    let form = [
        ("q", text),
        ("from", tag(tags::baidu(from))?),
        ("to", tag(tags::baidu(to))?),
        ("appid", app),
        ("salt", &salt),
        ("sign", &signature),
    ];
    let response: Value = request_json(
        client
            .post("https://fanyi-api.baidu.com/api/trans/vip/translate")
            .timeout(Duration::from_secs(15))
            .form(&form),
    )
    .await?;
    if let Some(code) = response.get("error_code") {
        return Err(rejected(code));
    }
    let results = response["trans_result"]
        .as_array()
        .ok_or(ServiceError::Response)?;
    Ok(results
        .iter()
        .map(|line| line["dst"].as_str().ok_or(ServiceError::Response))
        .collect::<Result<Vec<_>>>()?
        .join("\n"))
}

pub(super) async fn niutrans(
    client: &Client,
    key: &str,
    text: &str,
    from: &str,
    to: &str,
) -> Result<String> {
    let text: String = text.chars().take(5000).collect();
    let form = [
        ("apikey", key),
        ("src_text", &text),
        ("from", tag(tags::niutrans(from))?),
        ("to", tag(tags::niutrans(to))?),
        ("source", "Transio"),
    ];
    let response: Value = request_json(
        client
            .post("https://api.niutrans.com/NiuTransServer/translation")
            .timeout(Duration::from_secs(15))
            .form(&form),
    )
    .await?;
    if let Some(code) = response.get("error_code") {
        return Err(rejected(code));
    }
    response["tgt_text"]
        .as_str()
        .map(str::to_owned)
        .ok_or(ServiceError::Response)
}

pub(super) async fn caiyun(
    client: &Client,
    key: &str,
    text: &str,
    from: &str,
    to: &str,
) -> Result<String> {
    let from = tag(tags::caiyun(from))?;
    let to = tag(tags::caiyun(to))?;
    if from == to {
        return Err(ServiceError::Invalid(
            "Caiyun requires two different languages.",
        ));
    }
    let response: Value = request_json(client.post("https://api.interpreter.caiyunai.com/v1/translator")
        .timeout(Duration::from_secs(15)).header("x-authorization", format!("token {key}"))
        .json(&json!({"source": text.split('\n').collect::<Vec<_>>(), "trans_type": format!("{from}2{to}"), "media": "text", "request_id": "Transio", "detect": from == "auto"}))).await?;
    let output = response["target"]
        .as_array()
        .ok_or(ServiceError::Response)?;
    Ok(output
        .iter()
        .map(|line| line.as_str().ok_or(ServiceError::Response))
        .collect::<Result<Vec<_>>>()?
        .join("\n"))
}

pub(super) async fn doubao(
    client: &Client,
    key: &str,
    model: &str,
    text: &str,
    from: &str,
    to: &str,
) -> Result<String> {
    let options = json!({"source_language": tag(tags::doubao(from))?, "target_language": tag(tags::doubao(to))?});
    let response: Value = request_json(client.post("https://ark.cn-beijing.volces.com/api/v3/responses")
        .bearer_auth(key)
        .json(&json!({"model": model, "stream": false, "input":[{"role":"user","content":[{"type":"input_text","text":text,"translation_options":options}]}]}))).await?;
    let output = response["output"]
        .as_array()
        .ok_or(ServiceError::Response)?;
    Ok(output
        .iter()
        .filter(|message| message["type"] == "message")
        .filter_map(|message| message["content"].as_array())
        .flatten()
        .filter(|block| block["type"] == "output_text")
        .filter_map(|block| block["text"].as_str())
        .collect())
}

/// Use a Translator resource rather than a browser session. Global resources
/// authenticate with a key alone; regional resources require their region.
pub(super) async fn microsoft(
    client: &Client,
    region: &str,
    key: &str,
    text: &str,
    from: &str,
    to: &str,
) -> Result<String> {
    let mut params = vec![("api-version", "3.0"), ("to", tag(tags::microsoft(to))?)];
    if from != "auto" {
        params.push(("from", tag(tags::microsoft(from))?));
    }
    let mut request = client
        .post("https://api.cognitive.microsofttranslator.com/translate")
        .query(&params)
        .timeout(Duration::from_secs(15))
        .header("Ocp-Apim-Subscription-Key", key)
        .json(&json!([{"Text":text}]));
    if !region.is_empty() {
        request = request.header("Ocp-Apim-Subscription-Region", region);
    }
    let response: Value = request_json(request).await?;
    response
        .pointer("/0/translations/0/text")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or(ServiceError::Response)
}
