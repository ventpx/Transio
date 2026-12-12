//! Translation services used by the Easydict desktop application.
//!
//! Submit one future per selected provider on a Tokio runtime. Dropping the
//! future cancels local HTTP processing, including an in-progress response.

pub mod anki;
mod anki_template;
mod catalog;
pub mod credentials;
mod detect;
pub use detect::detect_language;
mod cli;
mod languages;
mod official;
mod signed;
mod stream;
mod tags;
pub use catalog::{PROFILES, ServiceProfile};
pub use stream::{ChatEvent, ChatStream, open_chat_stream, translate_progressively};
mod prompts;
mod result;
pub use result::{DictionaryEntry, Exchange, Phonetic, Translation, WordPart};
mod youdao;

pub use languages::LANGUAGES;
use reqwest::{Client, RequestBuilder, Url};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use std::sync::OnceLock;
use std::time::Duration;
use thiserror::Error;

#[derive(Clone)]
pub enum Provider {
    Named {
        profile: ServiceProfile,
        model: String,
        account: String,
        key: String,
    },
    Google,
    Youdao,
    Ollama {
        base_url: String,
        model: String,
    },
    OpenAi {
        endpoint: String,
        model: String,
        api_key: String,
    },
    DeepL {
        api_key: String,
    },
}

#[derive(Debug, Error)]
pub enum ServiceError {
    #[error("The translation CLI failed. Check that it is installed and signed in.")]
    Cli,
    #[error("The provider rejected the request (code {0}).")]
    Rejected(String),
    #[error("{0}")]
    Invalid(&'static str),
    #[error("The translation service timed out.")]
    Timeout,
    #[error("The translation service returned HTTP {0}.")]
    Status(reqwest::StatusCode),
    #[error("Could not reach the translation service: {0}")]
    Network(reqwest::Error),
    #[error("The service returned an unreadable response.")]
    Response,
    #[error("The service returned no translation.")]
    NoTranslation,
}

// Reuse connections and the TLS session across queries. A transient failure
// during client initialization can be retried with the next request.
fn client() -> Result<Client, ServiceError> {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    if let Some(client) = CLIENT.get() {
        return Ok(client.clone());
    }
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("Easydict")
        .build()
        .map_err(http_error)?;
    Ok(CLIENT.get_or_init(|| client).clone())
}

fn http_error(error: reqwest::Error) -> ServiceError {
    if error.is_timeout() {
        ServiceError::Timeout
    } else if error.is_decode() {
        ServiceError::Response
    } else {
        // Query URLs can contain the user's entire source text.
        ServiceError::Network(error.without_url())
    }
}

async fn request_json<T: DeserializeOwned>(request: RequestBuilder) -> Result<T, ServiceError> {
    let response = request.send().await.map_err(http_error)?;
    if !response.status().is_success() {
        return Err(ServiceError::Status(response.status()));
    }
    response.json().await.map_err(http_error)
}

fn validate(
    text: &str,
    source: &str,
    target: &str,
) -> Result<(&'static str, &'static str), ServiceError> {
    if text.trim().is_empty() {
        return Err(ServiceError::Invalid("Enter text to translate."));
    }
    let source_name = if source == "auto" {
        ""
    } else {
        languages::language_name(source).ok_or(ServiceError::Invalid("Unknown source language."))?
    };
    let target_name = languages::language_name(target)
        .ok_or(ServiceError::Invalid("Select a target language."))?;
    Ok((source_name, target_name))
}

/// Build the native chat-completions SSE request. The caller owns the
/// response stream and cancellation. Other providers return `Ok(None)`.
pub fn stream_request(
    provider: &Provider,
    text: &str,
    source: &str,
    target: &str,
) -> Result<Option<RequestBuilder>, ServiceError> {
    let (from, to) = validate(text, source, target)?;
    let (url, model, key) = match provider {
        Provider::Ollama { base_url, model } => (ollama_endpoint(base_url)?, model, None),
        Provider::OpenAi {
            endpoint,
            model,
            api_key,
        } => (endpoint_url(endpoint)?, model, Some(api_key.as_str())),
        Provider::Named {
            profile,
            model,
            key,
            ..
        } => match profile.api {
            catalog::Api::Chat(url) => {
                if key.is_empty() {
                    return Err(ServiceError::Invalid("Enter the service API key."));
                }
                (endpoint_url(url)?, model, Some(key.as_str()))
            }
            _ => return Ok(None),
        },
        _ => return Ok(None),
    };
    chat_request(
        &client()?,
        url,
        model,
        key,
        translation_messages(text, from, to),
        true,
    )
    .map(Some)
}

/// Translate using a single service, preserving embedded spaces and newlines.
/// Source may be `auto`; explicit languages use the codes in [`LANGUAGES`].
pub async fn translate(
    provider: &Provider,
    text: &str,
    source: &str,
    target: &str,
) -> Result<String, ServiceError> {
    Ok(translate_detailed(provider, text, source, target)
        .await?
        .text)
}

/// Return lookup metadata together with its translation using one request.
pub async fn translate_detailed(
    provider: &Provider,
    text: &str,
    source: &str,
    target: &str,
) -> Result<Translation, ServiceError> {
    let (source_name, target_name) = validate(text, source, target)?;
    let client = client()?;
    let result = match provider {
        Provider::Named {
            profile,
            model,
            account,
            key,
        } => {
            if profile.needs_key && key.is_empty() {
                return Err(ServiceError::Invalid("Enter the service API key."));
            }
            if profile.account_label.is_some()
                && !matches!(profile.api, catalog::Api::Microsoft)
                && account.is_empty()
            {
                return Err(ServiceError::Invalid(
                    "Enter the service account identifier.",
                ));
            }
            match profile.api {
                catalog::Api::Chat(url) => {
                    chat(
                        &client,
                        endpoint_url(url)?,
                        model,
                        Some(key),
                        text,
                        source_name,
                        target_name,
                    )
                    .await?
                }
                catalog::Api::Claude => {
                    official::claude(&client, key, model, text, source_name, target_name).await?
                }
                catalog::Api::ClaudeCode => {
                    cli::claude_code(model, text, source_name, target_name).await?
                }
                catalog::Api::YoudaoCloud => {
                    youdao::cloud_translation(&client, account, key, text, source, target).await?
                }
                catalog::Api::Baidu => {
                    official::baidu(&client, account, key, text, source, target).await?
                }
                catalog::Api::NiuTrans => {
                    official::niutrans(&client, key, text, source, target).await?
                }
                catalog::Api::Caiyun => {
                    official::caiyun(&client, key, text, source, target).await?
                }
                catalog::Api::Microsoft => {
                    official::microsoft(&client, account, key, text, source, target).await?
                }
                catalog::Api::Alibaba => {
                    signed::alibaba(&client, account, key, text, source, target).await?
                }
                catalog::Api::Volcano => {
                    signed::volcano(&client, account, key, text, source, target).await?
                }
                catalog::Api::Doubao => {
                    official::doubao(&client, key, model, text, source, target).await?
                }
            }
        }
        Provider::Youdao => return youdao::lookup(&client, text, source, target).await,
        Provider::Google => {
            let request = client
                .get("https://translate.google.com/translate_a/single")
                .query(&[
                    ("q", text),
                    ("sl", source),
                    ("tl", target),
                    ("dt", "t"),
                    ("dj", "1"),
                    ("ie", "UTF-8"),
                    ("client", "gtx"),
                ])
                .timeout(Duration::from_secs(15));
            let response: GoogleResponse = request_json(request).await?;
            response
                .sentences
                .into_iter()
                .filter_map(|sentence| sentence.trans)
                .collect()
        }
        Provider::DeepL { api_key } => {
            if api_key.trim().is_empty() {
                return Err(ServiceError::Invalid("Enter a DeepL API key."));
            }
            let url = if api_key.ends_with(":fx") {
                "https://api-free.deepl.com/v2/translate"
            } else {
                "https://api.deepl.com/v2/translate"
            };
            let mut body = json!({"text": [text], "target_lang": deepl_tag(target, true)});
            if source != "auto" {
                body["source_lang"] = json!(deepl_tag(source, false));
            }
            let response: DeepLResponse = request_json(
                client
                    .post(url)
                    .header(
                        reqwest::header::AUTHORIZATION,
                        format!("DeepL-Auth-Key {api_key}"),
                    )
                    .timeout(Duration::from_secs(15))
                    .json(&body),
            )
            .await?;
            response
                .translations
                .into_iter()
                .next()
                .ok_or(ServiceError::NoTranslation)?
                .text
        }
        Provider::Ollama { base_url, model } => {
            let endpoint = ollama_endpoint(base_url)?;
            chat(
                &client,
                endpoint,
                model,
                None,
                text,
                source_name,
                target_name,
            )
            .await?
        }
        Provider::OpenAi {
            endpoint,
            model,
            api_key,
        } => {
            let endpoint = endpoint_url(endpoint)?;
            chat(
                &client,
                endpoint,
                model,
                Some(api_key),
                text,
                source_name,
                target_name,
            )
            .await?
        }
    };
    if result.trim().is_empty() {
        Err(ServiceError::NoTranslation)
    } else {
        Ok(Translation {
            text: result,
            dictionary_entry: None,
        })
    }
}

fn deepl_tag(code: &str, target: bool) -> String {
    let tag = match (code, target) {
        ("zh-CN", true) => "ZH-HANS",
        ("zh-TW", true) => "ZH-HANT",
        ("zh-CN" | "zh-TW", false) => "ZH",
        ("pt", true) => "PT-BR",
        ("pt-PT", false) => "PT",
        ("iw", _) => "HE",
        ("no", _) => "NB",
        _ => code,
    };
    tag.to_ascii_uppercase()
}

fn endpoint_url(value: &str) -> Result<Url, ServiceError> {
    let url = Url::parse(value.trim())
        .map_err(|_| ServiceError::Invalid("Enter an HTTP or HTTPS service endpoint."))?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(ServiceError::Invalid(
            "Enter an HTTP or HTTPS endpoint without embedded credentials.",
        ));
    }
    Ok(url)
}

fn ollama_endpoint(base: &str) -> Result<Url, ServiceError> {
    let mut url = endpoint_url(base)?;
    let path = url.path().trim_end_matches('/');
    let suffix = if path.ends_with("/chat/completions") {
        ""
    } else if path.ends_with("/v1") {
        "/chat/completions"
    } else {
        "/v1/chat/completions"
    };
    url.set_path(&format!("{path}{suffix}"));
    Ok(url)
}

fn translation_prompt(text: &str, from: &str, to: &str) -> String {
    let instruction = if from.is_empty() {
        "Translate the following text".to_owned()
    } else {
        format!("Translate the following {from} text")
    };
    format!(r#"{instruction} into {to} text: """{text}""""#)
}

fn translation_messages(text: &str, from: &str, to: &str) -> Vec<serde_json::Value> {
    let mut messages = Vec::with_capacity(prompts::EXAMPLES.len() * 2 + 1);
    for (input, output) in prompts::EXAMPLES {
        messages.push(json!({"role": "user", "content": input}));
        messages.push(json!({"role": "assistant", "content": output}));
    }
    messages.push(json!({"role": "user", "content": translation_prompt(text, from, to)}));
    messages
}

fn chat_request(
    client: &Client,
    endpoint: Url,
    model: &str,
    key: Option<&str>,
    mut messages: Vec<serde_json::Value>,
    stream: bool,
) -> Result<RequestBuilder, ServiceError> {
    if model.trim().is_empty() {
        return Err(ServiceError::Invalid("Select a model before translating."));
    }
    messages.insert(0, json!({"role": "system", "content": prompts::SYSTEM}));
    let request = client.post(endpoint).json(&json!({
        "model": model.trim(),
        "stream": stream,
        "messages": messages,
    }));
    let request = match key.filter(|key| !key.is_empty()) {
        Some(key) => request.bearer_auth(key),
        None => request,
    };
    Ok(request)
}

async fn chat(
    client: &Client,
    endpoint: Url,
    model: &str,
    key: Option<&str>,
    text: &str,
    from: &str,
    to: &str,
) -> Result<String, ServiceError> {
    let request = chat_request(
        client,
        endpoint,
        model,
        key,
        translation_messages(text, from, to),
        false,
    )?;
    let response: ChatResponse = request_json(request).await?;
    response
        .choices
        .into_iter()
        .next()
        .and_then(|choice| choice.message.content)
        .ok_or(ServiceError::NoTranslation)
}

#[derive(Deserialize)]
struct GoogleResponse {
    sentences: Vec<Sentence>,
}
#[derive(Deserialize)]
struct Sentence {
    trans: Option<String>,
}
#[derive(Deserialize)]
struct DeepLResponse {
    translations: Vec<DeepLTranslation>,
}
#[derive(Deserialize)]
struct DeepLTranslation {
    text: String,
}
#[derive(Deserialize)]
struct ChatResponse {
    choices: Vec<Choice>,
}
#[derive(Deserialize)]
struct Choice {
    message: Message,
}
#[derive(Deserialize)]
struct Message {
    content: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ollama_preserves_reverse_proxy_prefixes_and_full_endpoints() {
        for base in [
            "http://localhost:11434/custom",
            "http://localhost:11434/custom/v1/",
            "http://localhost:11434/custom/v1/chat/completions",
        ] {
            assert_eq!(
                ollama_endpoint(base).unwrap().as_str(),
                "http://localhost:11434/custom/v1/chat/completions"
            );
        }
    }

    #[tokio::test]
    #[ignore = "Calls the live Youdao dictionary"]
    async fn live_youdao_looks_up_words_in_both_directions() {
        for (word, source, target, expected) in [
            ("hello", "en", "zh-CN", "好"),
            ("美", "zh-CN", "en", "beauty"),
            ("bonjour", "fr", "zh-CN", "好"),
            ("こんにちは", "ja", "zh-CN", "好"),
            ("안녕하세요", "ko", "zh-CN", "好"),
        ] {
            let result = translate(&Provider::Youdao, word, source, target)
                .await
                .unwrap();
            assert!(result.contains(expected), "unexpected definition: {result}");
        }
    }

    #[tokio::test]
    #[ignore = "Calls the live Google service"]
    async fn live_google_translates_english_to_chinese() {
        let translation = translate(&Provider::Google, "hello", "en", "zh-CN")
            .await
            .unwrap();
        assert!(
            translation.contains("你好") || translation.contains("您好"),
            "unexpected translation: {translation}"
        );
    }
}
