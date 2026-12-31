//! Optional loopback HTTP interface for Transio desktop clients.
mod content;
mod errors;
mod multipart;
mod routes;
mod stream;

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderMap, StatusCode, Uri, header, uri::Authority},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{MethodFilter, any},
};
use content::Content;
use serde_json::{Value, json};
use std::{
    collections::HashMap, future::Future, io, io::Write, net::SocketAddr, path::PathBuf, sync::Arc,
};
use tokio::net::TcpListener;
use transio_mdict::Dictionary;
use transio_services::{Provider, QueryMode, detect_language};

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
            "Transio HTTP requires a loopback listener.",
        ));
    }
    let app = routes::configure(Router::new(), |router, (method, path, endpoint)| {
        use routes::{Endpoint, Method};
        let method = match method {
            Method::Get => MethodFilter::GET,
            Method::Post => MethodFilter::POST,
        };
        // Vapor returns a plain 404 (without an Allow header) for a wrong method.
        let route = any(not_found);
        let handler = match endpoint {
            Endpoint::Greeting => {
                route.on(method, || async { "Hello, Welcome to Transio server!" })
            }
            Endpoint::Translate => route.on(method, translate),
            Endpoint::StreamTranslate => route.on(method, stream::translate),
            Endpoint::Ocr => route
                .on(method, ocr)
                .layer(DefaultBodyLimit::max(10 * 1024 * 1024)),
            Endpoint::Detect => route.on(method, detect),
            Endpoint::SelectedText => route.on(method, selected_text),
        };
        router.route(path, handler)
    })
    .fallback(not_found)
    .with_state(Arc::new(config));
    // Normalize before the inner router performs its path lookup.
    let app = Router::new()
        .fallback_service(app)
        .layer(middleware::from_fn_with_state(addr, guard_origin));
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await
}

async fn not_found() -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "Not Found".to_owned())
}

async fn guard_origin(State(addr): State<SocketAddr>, mut req: Request, next: Next) -> Response {
    if !trusted_headers(req.headers(), addr) {
        return ApiError(StatusCode::FORBIDDEN, "Local requests only.".to_owned()).into_response();
    }
    let uri = req.uri();
    let path = uri.path();
    if path.len() > 1 && (path.ends_with('/') || path.starts_with("//")) {
        let mut clean = format!("/{}", path.trim_matches('/'));
        if let Some(query) = uri.query() {
            clean.push('?');
            clean.push_str(query);
        }
        if let Ok(normalized) = clean.parse() {
            *req.uri_mut() = normalized;
        }
    }
    next.run(req).await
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

struct Translation {
    text: String,
    source_language: Option<String>,
    target_language: String,
    service_type: String,
    query_type: u64,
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

enum Service<'a> {
    MDict,
    #[cfg(target_os = "macos")]
    AppleDictionary,
    #[cfg(target_os = "macos")]
    AppleTranslation,
    Provider(&'a Provider),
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

    fn notify(&self, config: &ServerConfig, source: &str, translation: impl FnOnce() -> String) {
        let Some(callback) = &config.on_translation else {
            return;
        };
        let translation = translation();
        if !translation.is_empty() {
            callback(CompletedTranslation {
                text: self.text.clone(),
                source: wire_tag(source).to_owned(),
                target: self.target_language.clone(),
                service: self.service_type.clone(),
                translation,
            });
        }
    }

    fn resolve<'a>(&self, config: &'a ServerConfig) -> Result<Service<'a>, ApiError> {
        let service = match self.service_type.as_str() {
            "MDict" => Service::MDict,
            #[cfg(target_os = "macos")]
            "AppleDictionary" if config.apple_dictionary => Service::AppleDictionary,
            #[cfg(target_os = "macos")]
            "Apple" if config.apple_translation => Service::AppleTranslation,
            name => config
                .providers
                .get(name)
                .map(Service::Provider)
                .ok_or_else(|| errors::unsupported_service(name))?,
        };
        Ok(service)
    }

    fn not_streaming(&self) -> ApiError {
        errors::api(&format!(
            "{} is not stream service, which does not support 'streamTranslate'. Please use 'translate' instead.",
            self.service_type
        ))
    }

    fn checked_mode(&self) -> Result<QueryMode, ApiError> {
        if self.text.trim().is_empty() {
            return Err(ApiError::bad("Enter text to translate."));
        }
        // StreamService defaults to translation unless the user explicitly
        // selects dictionary (bit 1) or sentence analysis (bit 2).
        match self.query_type {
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
    body: Content,
) -> Result<Json<Value>, ApiError> {
    let request = body.translation()?;
    drop(body);
    let service = request.resolve(&config)?;
    if let Service::Provider(provider) = service
        && provider.is_streaming()
    {
        return Err(errors::api(&format!(
            "{} is stream service, which does not support 'translate'. Please use 'streamTranslate instead.",
            request.service_type
        )));
    }
    let source = request.source().to_owned();
    let target = service_tag(&request.target_language);
    let provider = match service {
        Service::MDict => {
            if request.text.is_empty() && matches!(source.as_str(), "" | "auto") {
                return Err(errors::parameter("detectText cannot be nil"));
            }
            let query = request.text.clone();
            let paths = config.dictionaries.clone();
            let (loaded, definitions) = tokio::task::spawn_blocking(move || {
                let mut loaded = false;
                let definitions = paths
                    .iter()
                    .filter_map(|path| {
                        let dictionary = Dictionary::open(path).ok()?;
                        loaded = true;
                        dictionary.lookup(&query).ok().flatten()
                    })
                    .collect::<Vec<_>>();
                (loaded, definitions)
            })
            .await
            .map_err(ApiError::bad)?;
            if definitions.is_empty() {
                return Err(errors::no_dictionary_result(loaded));
            }
            request.notify(&config, &source, || definitions.join("\n"));
            // The original endpoint includes HTMLStrings only for AppleDictionary.
            return Ok(Json(
                json!({"translatedText":"", "sourceLanguage":wire_tag(&source)}),
            ));
        }
        #[cfg(target_os = "macos")]
        Service::AppleDictionary => {
            request.checked_mode()?;
            let word = request.text.clone();
            let names = request.apple_dictionary_names.clone();
            let entries = tokio::task::spawn_blocking(move || {
                transio_platform::apple_dictionary_entries(&word, names.as_deref())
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
            request.notify(&config, &source, || definition.clone());
            return Ok(Json(
                json!({"translatedText":definition, "sourceLanguage":wire_tag(&source), "HTMLStrings":html}),
            ));
        }
        #[cfg(target_os = "macos")]
        Service::AppleTranslation => {
            request.checked_mode()?;
            let (text, from, to) = (request.text.clone(), source.clone(), target.to_owned());
            let result = tokio::task::spawn_blocking(move || {
                transio_platform::apple_translate(&text, &from, &to)
            })
            .await
            .map_err(ApiError::bad)?
            .map_err(ApiError::bad)?;
            request.notify(&config, &source, || result.clone());
            return Ok(Json(
                json!({"translatedText":result, "sourceLanguage":wire_tag(&source)}),
            ));
        }
        Service::Provider(provider) => provider,
    };
    let mode = request.checked_mode()?;
    let result =
        transio_services::translate_query(provider, &request.text, &source, target, mode, |_| {})
            .await
            .map_err(ApiError::bad)?;
    request.notify(&config, &source, || result.text.clone());
    let mut response = json!({"sourceLanguage":wire_tag(&source)});
    response["translatedText"] = Value::String(result.text);
    if let Some(entry) = result.dictionary_entry {
        response["dictionaryEntry"] = json!(entry);
    }
    Ok(Json(response))
}

async fn detect(body: Content) -> Result<Json<Value>, ApiError> {
    let text = body.required("text")?;
    if text.is_empty() {
        return Err(errors::parameter("detectText cannot be nil"));
    }
    Ok(Json(
        json!({"sourceLanguage":wire_tag(detect_language(&text).unwrap_or("auto"))}),
    ))
}

async fn ocr(body: Content) -> Result<Json<Value>, ApiError> {
    let bytes = body.image()?;
    let language = body
        .optional("sourceLanguage")?
        .as_deref()
        .map(service_tag)
        .unwrap_or("auto")
        .to_owned();
    drop(body);
    let (text, language) = tokio::task::spawn_blocking(move || {
        // HEIF and PDF can be read by platform decoders despite being
        // outside the formats recognized by the Rust image crate.
        let looks_valid = match image::guess_format(&bytes) {
            Ok(format) if format.reading_enabled() => {
                image::ImageReader::with_format(io::Cursor::new(&bytes), format)
                    .into_dimensions()
                    .is_ok()
            }
            Ok(_) => true,
            Err(_) => bytes.get(4..8) == Some(b"ftyp") || bytes.starts_with(b"%PDF-"),
        };
        if !looks_valid {
            return Err(errors::parameter("ocr image cannot be nil"));
        }
        let mut file = tempfile::NamedTempFile::new().map_err(ApiError::bad)?;
        file.write_all(&bytes).map_err(ApiError::bad)?;
        drop(bytes);
        let text =
            transio_platform::recognize_image(file.path(), &language).map_err(ApiError::bad)?;
        let lang = if language == "auto" {
            detect_language(&text).unwrap_or("auto").to_owned()
        } else {
            language
        };
        Ok::<_, ApiError>((text, lang))
    })
    .await
    .map_err(ApiError::bad)??;
    Ok(Json(
        json!({"ocrText":text, "sourceLanguage":wire_tag(&language)}),
    ))
}

async fn selected_text() -> Result<Json<Value>, ApiError> {
    let text = tokio::task::spawn_blocking(transio_platform::selected_text)
        .await
        .map_err(ApiError::bad)?
        .map_err(ApiError::bad)?;
    Ok(Json(json!({"selectedText":text})))
}
