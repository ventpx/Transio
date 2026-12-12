//! Both transports used by DeepLService+Translate. A configured account
//! always uses the official API. Never retry a rejected account as anonymous.
use crate::{Client, DeepLResponse, ServiceError, deepl_tag, request_json};
use serde_json::{Value, json};
use std::{
    sync::LazyLock,
    time::{Duration, Instant},
};
use tokio::sync::Mutex;
use uuid::Uuid;

fn web_code(code: &str, target: bool) -> &str {
    match (code, target) {
        ("zh-CN", true) => "zh-Hans",
        ("zh-TW", true) => "zh-Hant",
        ("zh-CN" | "zh-TW", false) => "zh",
        ("en", true) => "en-US",
        ("pt", _) => "pt-BR",
        ("iw", _) => "he",
        ("no", _) => "nb",
        _ => code,
    }
}

fn version(value: &Value) -> Option<&str> {
    let entries = value["results"].as_array()?;
    let [app] = entries.as_slice() else {
        return None;
    };
    if value["resultCount"] != 1
        || app["trackId"] != 1552407475
        || app["bundleId"] != "com.linguee.DeepLMobileTranslator"
        || app["artistName"] != "DeepL SE"
    {
        return None;
    }
    let number = app["version"].as_str()?;
    let parts = number.split('.');
    ((2..=4).contains(&parts.clone().count())
        && parts
            .into_iter()
            .all(|part| !part.is_empty() && part.bytes().all(|ch| ch.is_ascii_digit())))
    .then_some(number)
}

/// Only the app identifier goes to Apple's catalog. Do not forward query text.
async fn app_version(client: &Client) -> String {
    static VERSION: Mutex<Option<(Instant, String)>> = Mutex::const_new(None);
    let mut cached = VERSION.lock().await;
    if let Some((expires, value)) = &*cached
        && *expires > Instant::now()
    {
        return value.clone();
    }
    let lookup = request_json::<Value>(
        client
            .get("https://itunes.apple.com/lookup?id=1552407475&country=us")
            .timeout(Duration::from_secs(3)),
    )
    .await;
    let (duration, value) = if let Some(value) = lookup.as_ref().ok().and_then(version) {
        (Duration::from_secs(24 * 3600), value.to_owned())
    } else {
        (
            Duration::from_secs(900),
            cached
                .as_ref()
                .map_or_else(|| "26.60".to_owned(), |(_, value)| value.clone()),
        )
    };
    *cached = Some((Instant::now() + duration, value.clone()));
    value
}

pub(super) async fn translate(
    client: &Client,
    key: &str,
    text: &str,
    source: &str,
    target: &str,
) -> Result<String, ServiceError> {
    static INSTANCE: LazyLock<String> = LazyLock::new(|| Uuid::new_v4().to_string());
    static SESSION: LazyLock<String> = LazyLock::new(|| Uuid::new_v4().to_string());
    let mut body = json!({"text":[text]});
    let request = if key.trim().is_empty() {
        let app = app_version(client).await;
        body["usage_type"] = json!("translate");
        body["target_lang"] = json!(web_code(target, true));
        if source != "auto" {
            body["source_lang"] = json!(web_code(source, false));
        }
        body["app_information"] = json!({"os":"iOS","os_version":"26.0","app_version":app,"app_build":"5443737","instance_id":INSTANCE.as_str()});
        client
            .post("https://oneshot-free.www.deepl.com/v1/translate")
            .header("Authorization", "None")
            .header(
                "User-Agent",
                format!("DeepL/{app} CFNetwork/3826.600.41 Darwin/25.0.0"),
            )
            .header("x-app-os-version", "26.0")
            .header("x-app-instance-id", INSTANCE.as_str())
            .header("x-app-session-id", SESSION.as_str())
    } else {
        let url = if key.ends_with(":fx") {
            "https://api-free.deepl.com/v2/translate"
        } else {
            "https://api.deepl.com/v2/translate"
        };
        body["target_lang"] = json!(deepl_tag(target, true));
        if source != "auto" {
            body["source_lang"] = json!(deepl_tag(source, false));
        }
        client.post(url).header(
            reqwest::header::AUTHORIZATION,
            format!("DeepL-Auth-Key {key}"),
        )
    };
    let response: DeepLResponse =
        request_json(request.timeout(Duration::from_secs(15)).json(&body)).await?;
    response
        .translations
        .into_iter()
        .next()
        .map(|t| t.text)
        .ok_or(ServiceError::NoTranslation)
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    #[ignore = "Calls the live DeepL interactive endpoint and version catalog"]
    async fn live_deepl_translates_without_account() {
        let result = super::translate(&crate::client().unwrap(), "", "hello", "en", "zh-CN")
            .await
            .unwrap();
        assert!(result.contains('好'), "{result}");
    }
}
