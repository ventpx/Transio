//! Optional loopback HTTP interface for Easydict desktop clients.
mod errors;
mod stream;

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Request, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode, Uri, header, uri::Authority},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use easydict_mdict::Dictionary;
use easydict_services::{Provider, QueryMode, detect_language};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap, future::Future, io, io::Write, net::SocketAddr, path::PathBuf, sync::Arc,
};
use tokio::net::TcpListener;

/// Providers and paths explicitly enabled by the user. Keys never come from HTTP requests.
#[derive(Clone, Default)]
pub struct ServerConfig {
    pub providers: HashMap<String, Provider>,
    pub first_language: Option<String>,
    pub dictionaries: Vec<PathBuf>,
    pub apple_dictionary: bool,
    pub apple_translation: bool,
    pub on_translation: Option<Arc<dyn Fn(CompletedTranslation) + Send + Sync>>,
}

/// Completed results forwarded to the desktop's optional vocabulary notebook.
pub struct CompletedTranslation {
    pub text: String,
    pub source: String,
    pub target: String,
    pub service: String,
    pub translation: String,
}

/// Serve only the supplied loopback socket, releasing it when shutdown finishes.
pub async fn serve(
    listener: TcpListener,
    config: ServerConfig,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    let addr = listener.local_addr()?;
    if !addr.ip().is_loopback() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Easydict HTTP requires a loopback listener.",
        ));
    }
    let app = Router::new()
        .route("/", get(|| async { "Hello, Welcome to Easydict server!" }))
        .route("/translate", post(translate))
        .route("/streamTranslate", post(stream::translate))
        .route("/detect", post(detect))
        .route("/selectedText", get(selected_text))
        .route(
            "/ocr",
            post(ocr).layer(DefaultBodyLimit::max(10 * 1024 * 1024)),
        )
        .fallback(|| async { ApiError(StatusCode::NOT_FOUND, "Not Found".to_owned()) })
        .layer(middleware::from_fn_with_state(addr, guard_origin))
        .with_state(Arc::new(config));
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await
}

async fn guard_origin(State(addr): State<SocketAddr>, req: Request, next: Next) -> Response {
    if trusted_headers(req.headers(), addr) {
        next.run(req).await
    } else {
        ApiError(StatusCode::FORBIDDEN, "Local requests only.".to_owned()).into_response()
    }
}

fn trusted_headers(headers: &HeaderMap, addr: SocketAddr) -> bool {
    let Some(host) = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.parse::<Authority>().ok())
    else {
        return false;
    };
    let hostname = host.host().trim_matches(['[', ']']);
    if !(hostname.eq_ignore_ascii_case("localhost") || hostname.parse().ok() == Some(addr.ip()))
        || host.port_u16().unwrap_or(80) != addr.port()
    {
        return false;
    }
    if let Some(site) = headers.get("sec-fetch-site")
        && !matches!(site.as_bytes(), b"same-origin" | b"none")
    {
        return false;
    }
    [header::ORIGIN, header::REFERER].iter().all(|key| {
        headers.get(key).is_none_or(|value| {
            value
                .to_str()
                .ok()
                .and_then(|s| s.parse::<Uri>().ok())
                .is_some_and(|uri| {
                    uri.scheme_str() == Some("http") && uri.authority() == Some(&host)
                })
        })
    })
}

struct ApiError(StatusCode, String);

impl ApiError {
    fn bad(reason: impl ToString) -> Self {
        Self(StatusCode::BAD_REQUEST, reason.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error":true, "reason":self.1}))).into_response()
    }
}

fn input<T>(body: Result<Json<T>, JsonRejection>) -> Result<T, ApiError> {
    body.map(|v| v.0).map_err(|e| {
        let status = if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
            e.status()
        } else {
            StatusCode::BAD_REQUEST
        };
        ApiError(status, errors::decoding(e.body_text()))
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Translation {
    text: String,
    source_language: Option<String>,
    target_language: String,
    service_type: String,
    query_type: Option<u64>,
    #[cfg(target_os = "macos")]
    apple_dictionary_names: Option<Vec<String>>,
}

fn service_tag(tag: &str) -> &str {
    match tag {
        "zh-Hans" => "zh-CN",
        "zh-Hant" => "zh-TW",
        "he" => "iw",
        "und" => "auto",
        _ => tag,
    }
}

fn wire_tag(tag: &str) -> &str {
    match tag {
        "zh-CN" => "zh-Hans",
        "zh-TW" => "zh-Hant",
        "iw" => "he",
        "auto" => "und",
        _ => tag,
    }
}

impl Translation {
    fn source(&self) -> &str {
        self.source_language
            .as_deref()
            .map(service_tag)
            .filter(|s| *s != "auto")
            .or_else(|| detect_language(&self.text))
            .unwrap_or("auto")
    }

    fn notify(&self, config: &ServerConfig, source: &str, translation: String) {
        if let Some(callback) = &config.on_translation
            && !translation.is_empty()
        {
            callback(CompletedTranslation {
                text: self.text.clone(),
                source: wire_tag(source).to_owned(),
                target: self.target_language.clone(),
                service: self.service_type.clone(),
                translation,
            });
        }
    }

    fn check(&self) -> Result<(), ApiError> {
        if self.text.trim().is_empty() {
            return Err(ApiError::bad("Enter text to translate."));
        }
        self.mode().map(|_| ())
    }

    fn mode(&self) -> Result<QueryMode, ApiError> {
        // StreamService defaults to translation unless the user explicitly
        // selects dictionary (bit 1) or sentence analysis (bit 2).
        match self.query_type.unwrap_or(0) {
            0 | 1 => Ok(QueryMode::Translation),
            2 => Ok(QueryMode::Dictionary),
            4 => Ok(QueryMode::Sentence),
            _ => Err(ApiError::bad(
                "This service does not support the requested query type.",
            )),
        }
    }
}

async fn translate(
    State(config): State<Arc<ServerConfig>>,
    body: Result<Json<Translation>, JsonRejection>,
) -> Result<Json<Value>, ApiError> {
    let request = input(body)?;
    request.check()?;
    let source = request.source().to_owned();
    let target = service_tag(&request.target_language);
    if request.service_type == "MDict" {
        let query = request.text.clone();
        let paths = config.dictionaries.clone();
        let definitions = tokio::task::spawn_blocking(move || {
            paths
                .iter()
                .filter_map(|path| {
                    Dictionary::open(path)
                        .and_then(|d| d.lookup(&query))
                        .ok()
                        .flatten()
                })
                .collect::<Vec<_>>()
        })
        .await
        .map_err(ApiError::bad)?;
        if definitions.is_empty() {
            return Err(ApiError::bad("No dictionary result."));
        }
        request.notify(&config, &source, definitions.join("\n"));
        // The original endpoint includes HTMLStrings only for AppleDictionary.
        return Ok(Json(
            json!({"translatedText":"", "sourceLanguage":wire_tag(&source)}),
        ));
    }
    #[cfg(target_os = "macos")]
    if request.service_type == "AppleDictionary" && config.apple_dictionary {
        let word = request.text.clone();
        let names = request.apple_dictionary_names.clone();
        let entries = tokio::task::spawn_blocking(move || {
            easydict_platform::apple_dictionary_entries(&word, names.as_deref())
        })
        .await
        .map_err(ApiError::bad)?
        .map_err(ApiError::bad)?;
        if entries.is_empty() {
            return Err(ApiError::bad("No dictionary result."));
        }
        let definition = entries
            .iter()
            .map(|e| e.text.as_str())
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let html = entries.into_iter().map(|e| e.html).collect::<Vec<_>>();
        request.notify(&config, &source, definition.clone());
        return Ok(Json(
            json!({"translatedText":definition, "sourceLanguage":wire_tag(&source), "HTMLStrings":html}),
        ));
    }
    #[cfg(target_os = "macos")]
    if request.service_type == "Apple" && config.apple_translation {
        let (text, from, to) = (request.text.clone(), source.clone(), target.to_owned());
        let result = tokio::task::spawn_blocking(move || {
            easydict_platform::apple_translate(&text, &from, &to)
        })
        .await
        .map_err(ApiError::bad)?
        .map_err(ApiError::bad)?;
        request.notify(&config, &source, result.clone());
        return Ok(Json(
            json!({"translatedText":result, "sourceLanguage":wire_tag(&source)}),
        ));
    }
    let result = {
        let provider = config
            .providers
            .get(&request.service_type)
            .ok_or_else(|| errors::unsupported_service(&request.service_type))?;
        if provider.is_streaming() {
            return Err(errors::api(&format!(
                "{} is stream service, which does not support 'translate'. Please use 'streamTranslate instead.",
                request.service_type
            )));
        }
        easydict_services::translate_query(
            provider,
            &request.text,
            &source,
            target,
            request.mode()?,
            |_| {},
        )
        .await
        .map_err(ApiError::bad)?
    };
    request.notify(&config, &source, result.text.clone());
    let mut response = json!({"translatedText":result.text,"sourceLanguage":wire_tag(&source)});
    if let Some(entry) = result.dictionary_entry {
        response["dictionaryEntry"] = json!(entry);
    }
    Ok(Json(response))
}

#[derive(Deserialize)]
struct Detect {
    text: String,
}

async fn detect(body: Result<Json<Detect>, JsonRejection>) -> Result<Json<Value>, ApiError> {
    let text = input(body)?.text;
    Ok(Json(
        json!({"sourceLanguage":wire_tag(detect_language(&text).unwrap_or("auto"))}),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Ocr {
    image_data: String,
    source_language: Option<String>,
}

async fn ocr(body: Result<Json<Ocr>, JsonRejection>) -> Result<Json<Value>, ApiError> {
    let source = input(body)?;
    let bytes = STANDARD
        .decode(source.image_data)
        .map_err(|_| ApiError::bad("Invalid base64 imageData."))?;
    if bytes.is_empty() {
        return Err(ApiError::bad("Empty imageData."));
    }
    let language = source
        .source_language
        .as_deref()
        .map(service_tag)
        .unwrap_or("auto")
        .to_owned();
    let (text, language) = tokio::task::spawn_blocking(move || {
        let mut file = tempfile::NamedTempFile::new().map_err(|e| e.to_string())?;
        file.write_all(&bytes).map_err(|e| e.to_string())?;
        let text = easydict_platform::recognize_image(file.path(), &language)?;
        let lang = if language == "auto" {
            detect_language(&text).unwrap_or("auto").to_owned()
        } else {
            language
        };
        Ok::<_, String>((text, lang))
    })
    .await
    .map_err(ApiError::bad)?
    .map_err(ApiError::bad)?;
    Ok(Json(
        json!({"ocrText":text, "sourceLanguage":wire_tag(&language)}),
    ))
}

async fn selected_text() -> Result<Json<Value>, ApiError> {
    let text = tokio::task::spawn_blocking(easydict_platform::selected_text)
        .await
        .map_err(ApiError::bad)?
        .map_err(ApiError::bad)?;
    Ok(Json(json!({"selectedText":text})))
}
