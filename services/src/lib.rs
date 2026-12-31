//! Translation services used by the Transio desktop application.
//!
//! Submit one future per selected provider on a Tokio runtime. Dropping the
//! future cancels local HTTP processing, including an in-progress response.

pub mod anki;
mod anki_template;
mod catalog;
pub mod credentials;
mod deepl;
mod detect;
mod google;
mod recent;
pub use detect::{Detection, detect_language};
mod cli;
mod languages;
mod ocr;
mod official;
pub use ocr::{YoudaoOcr, validate_vision, vision_ocr, youdao_cloud_ocr, youdao_ocr};
mod signed;
mod stream;
mod tags;
pub use catalog::{OLLAMA_MODEL, OPENAI_MODEL, PROFILES, ServiceProfile};
pub use prompts::QueryMode;
pub use stream::{
    ChatEvent, ChatStream, open_chat_stream, query_stream, translate_progressively,
    translate_query, translate_query_with_answer,
};
mod prompts;
mod result;
pub use result::{DictionaryEntry, Exchange, Phonetic, SimpleWord, Translation, WordPart};
mod youdao;

pub use languages::LANGUAGES;
use reqwest::{Client, RequestBuilder, Url};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use std::sync::Mutex;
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
    Google {
        api_key: String,
    },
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

impl Provider {
    /// The transport determines which local HTTP route can serve the query.
    pub fn is_streaming(&self) -> bool {
        match self {
            Self::Named { profile, .. } => matches!(
                profile.api,
                catalog::Api::Chat(_) | catalog::Api::Claude | catalog::Api::Cli(_)
            ),
            Self::OpenAi { .. } | Self::Ollama { .. } => true,
            _ => false,
        }
    }
}

#[derive(Debug, Error)]
pub enum ServiceError {
    #[error("The translation CLI failed. Check that it is installed and signed in.")]
    Cli,
    #[error("The provider rejected the request (code {0}).")]
    Rejected(String),
    #[error("{0}")]
    Invalid(&'static str),
    #[error("The image is too large for the OCR service.")]
    ImageTooLarge,
    #[error("Could not decode the OCR image.")]
    InvalidImage,
    #[error(
        "Youdao rejected anonymous OCR. Configure Youdao Cloud Image Translation or select local OCR."
    )]
    AnonymousOcrRejected,
    #[error("No text was recognized in this image.")]
    NoRecognizedText,
    #[error("The selected model does not support image input.")]
    UnsupportedImage,
    #[error("Enter or load the API key for the selected OCR service.")]
    MissingOcrKey,
    #[error("Select a model for image recognition.")]
    MissingOcrModel,
    #[error("Enter a valid OCR service URL.")]
    InvalidOcrEndpoint,
    #[error("The OCR service has insufficient credit.")]
    OcrCredit,
    #[error("The translation service timed out.")]
    Timeout,
    #[error("The translation service returned HTTP {0}.")]
    Status(reqwest::StatusCode),
    #[error("The service is temporarily rate limited (HTTP 429). Try again after {0}.")]
    RateLimited(chrono::DateTime<chrono::Local>),
    #[error("Could not reach the translation service: {0}")]
    Network(reqwest::Error),
    #[error("The service returned an unreadable response.")]
    Response,
    #[error("The service returned no translation.")]
    NoTranslation,
    #[error("No dictionary entry found.")]
    NoDictionaryEntry,
}

// Reuse connections and the TLS session across queries. A transient failure
// during client initialization can be retried with the next request.
fn client() -> Result<Client, ServiceError> {
    // Hyper's pool workers belong to the calling Tokio runtime. Never
    // reuse a pool after its owning window or server has shut down.
    static CLIENT: Mutex<Option<(tokio::runtime::Id, Client)>> = Mutex::new(None);
    let runtime = tokio::runtime::Handle::try_current()
        .ok()
        .map(|runtime| runtime.id());
    let mut cache = CLIENT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((id, client)) = &*cache
        && Some(*id) == runtime
    {
        return Ok(client.clone());
    }
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("Transio")
        .build()
        .map_err(http_error)?;
    *cache = runtime.map(|id| (id, client.clone()));
    Ok(client)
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
    request_for_mode(
        provider,
        text,
        source,
        target,
        target,
        QueryMode::Translation,
    )
}

fn request_for_mode(
    provider: &Provider,
    text: &str,
    source: &str,
    target: &str,
    answer: &str,
    mode: QueryMode,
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
            account,
        } => match profile.api {
            catalog::Api::Claude => {
                if key.is_empty() {
                    return Err(ServiceError::Invalid("Enter the service API key."));
                }
                return official::claude_request(
                    &client()?,
                    key,
                    model,
                    chat_messages(mode, text, from, to, answer),
                    true,
                )
                .map(Some);
            }
            catalog::Api::Chat(url) => {
                if profile.needs_key && key.is_empty() {
                    return Err(ServiceError::Invalid("Enter the service API key."));
                }
                (chat_endpoint(url, account)?, model, Some(key.as_str()))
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
        chat_messages(mode, text, from, to, answer),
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
    translate_mode(provider, text, source, target, QueryMode::Translation).await
}

async fn translate_mode(
    provider: &Provider,
    text: &str,
    source: &str,
    target: &str,
    mode: QueryMode,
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
                        chat_endpoint(url, account)?,
                        model,
                        Some(key),
                        text,
                        source_name,
                        target_name,
                    )
                    .await?
                }
                catalog::Api::Claude => {
                    official::claude(
                        &client,
                        key,
                        model,
                        chat_messages(mode, text, source_name, target_name, target),
                    )
                    .await?
                }
                catalog::Api::Cli(backend) => {
                    let stream = cli::stream(
                        backend,
                        model,
                        query_messages(mode, text, source_name, target_name, target),
                    )?;
                    return stream::collect(stream, |_| {}).await;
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
        Provider::Google { api_key } => {
            google::account(api_key)?
                .translate(&client, text, source, target)
                .await?
        }
        Provider::DeepL { api_key } => {
            deepl::translate(&client, api_key, text, source, target).await?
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

fn chat_endpoint(fixed: Option<&str>, custom: &str) -> Result<Url, ServiceError> {
    match fixed {
        Some(url) => endpoint_url(url),
        None => custom_chat_url(custom),
    }
}

/// Accept a server root, an OpenAI base URL or a full chat endpoint.
pub fn custom_chat_url(value: &str) -> Result<Url, ServiceError> {
    let mut url = endpoint_url(value)?;
    let path = url.path().trim_end_matches('/');
    if path.is_empty() {
        url.set_path("/v1/chat/completions");
    } else if !path.ends_with("/chat/completions") {
        url.set_path(&format!("{path}/chat/completions"));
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

fn prompt_name(name: &str) -> &str {
    match name {
        "Chinese (Simplified)" => "Simplified-Chinese",
        "Chinese (Traditional)" => "Traditional-Chinese",
        "Portuguese (Portugal)" => "Portuguese",
        "Portuguese (Brazil)" => "Brazilian-Portuguese",
        "" => "auto",
        _ => name,
    }
}

fn query_messages(
    mode: QueryMode,
    text: &str,
    from: &str,
    to: &str,
    answer: &str,
) -> Vec<(&'static str, String)> {
    use unicode_script::{Script, UnicodeScript};
    let from = if from.is_empty() {
        detect_language(text)
            .and_then(languages::language_name)
            .unwrap_or("auto")
    } else {
        from
    };
    let from = prompt_name(from);
    let word = match from {
        "English" => {
            !text.is_empty() && text.len() <= 20 && text.bytes().all(|c| c.is_ascii_alphabetic())
        }
        "Simplified-Chinese" | "Traditional-Chinese" => {
            text.chars().count() <= 4 && text.chars().all(|c| c.script() == Script::Han)
        }
        _ => false,
    };
    let phrase = from == "English"
        && text.split_whitespace().count() == 2
        && text.bytes().filter(|&c| c != b' ').count() <= 40
        && text.bytes().all(|c| c.is_ascii_alphabetic() || c == b' ');
    prompts::messages(
        mode,
        text,
        from,
        prompt_name(to),
        prompt_name(languages::language_name(answer).unwrap_or(to)),
        word,
        phrase,
    )
}

fn chat_messages(
    mode: QueryMode,
    text: &str,
    from: &str,
    to: &str,
    answer: &str,
) -> Vec<serde_json::Value> {
    query_messages(mode, text, from, to, answer)
        .into_iter()
        .map(|(role, content)| json!({"role":role,"content":content}))
        .collect()
}

fn chat_request(
    client: &Client,
    endpoint: Url,
    model: &str,
    key: Option<&str>,
    messages: Vec<serde_json::Value>,
    stream: bool,
) -> Result<RequestBuilder, ServiceError> {
    if model.trim().is_empty() {
        return Err(ServiceError::Invalid("Select a model before translating."));
    }
    #[derive(serde::Serialize)]
    struct Chat<'a> {
        model: &'a str,
        stream: bool,
        messages: Vec<serde_json::Value>,
    }
    let request = client.post(endpoint).json(&Chat {
        model: model.trim(),
        stream,
        messages,
    });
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
        chat_messages(QueryMode::Translation, text, from, to, to),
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
            let result = youdao::dictionary(&client().unwrap(), word, source, target)
                .await
                .unwrap()
                .text;
            assert!(result.contains(expected), "unexpected definition: {result}");
        }
    }

    #[tokio::test]
    #[ignore = "Calls the live Google service"]
    async fn live_google_translates_english_to_chinese() {
        let translation = translate(
            &Provider::Google {
                api_key: std::env::var("TRANSIO_GOOGLE_API_KEY").unwrap(),
            },
            "hello",
            "en",
            "zh-CN",
        )
        .await
        .unwrap();
        assert!(
            translation.contains("你好") || translation.contains("您好"),
            "unexpected translation: {translation}"
        );
    }
}
