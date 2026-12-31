use crate::{ApiError, Content, ServerConfig, Service, service_tag};
use axum::{
    extract::State,
    http::{HeaderValue, header},
    response::{IntoResponse, Response, Sse, sse::Event},
};
use futures_util::StreamExt;
use serde_json::json;
use std::{
    convert::Infallible,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};
use transio_services::{ChatEvent, Provider, ServiceError, query_stream};
use uuid::Uuid;

pub(super) async fn translate(
    State(config): State<Arc<ServerConfig>>,
    body: Content,
) -> Result<Response, ApiError> {
    let request = body.translation()?;
    drop(body);
    let service = request.resolve(&config)?;
    let provider = match service {
        Service::Provider(provider) if provider.is_streaming() => provider,
        _ => return Err(request.not_streaming()),
    };
    let model = match provider {
        Provider::OpenAi { model, .. }
        | Provider::Ollama { model, .. }
        | Provider::Named { model, .. } => model.clone(),
        _ => return Err(request.not_streaming()),
    };
    let mode = request.checked_mode()?;
    let source = request.source().to_owned();
    let target = service_tag(&request.target_language);
    let answer = config
        .first_language
        .as_deref()
        .map(service_tag)
        .unwrap_or(target);
    let stream = query_stream(provider, &request.text, &source, target, answer, mode)
        .await
        .map_err(ApiError::bad)?;
    let mut upstream = stream.ok_or_else(|| request.not_streaming())?;
    let stream = async_stream::stream! {
        let mut translation = config.on_translation.as_ref().map(|_| String::new());
        let mut completed = false;
        while let Some(event) = upstream.next().await {
            match event {
                Ok(ChatEvent::Chunk {
                    raw,
                    content,
                    finished,
                    ..
                }) => {
                    if let (Some(translation), Some(content)) = (&mut translation, content) {
                        translation.push_str(&content);
                    }
                    completed |= finished;
                    yield Ok::<_, Infallible>(Event::default().data(raw));
                }
                Ok(ChatEvent::Done) => {
                    completed = true;
                    break;
                }
                Ok(ChatEvent::Error { .. }) => {
                    // Provider error payloads can echo credentials, prompts and
                    // internal URLs. Only expose an application-owned message.
                    completed = false;
                    yield Ok(error_event(&model, "The translation service returned an error."));
                    break;
                }
                Err(error) => {
                    completed = false;
                    let message = match error {
                        ServiceError::Network(_) => "Could not reach the translation service.".to_owned(),
                        ServiceError::Rejected(_) => "The translation service rejected the request.".to_owned(),
                        other => other.to_string(),
                    };
                    yield Ok(error_event(&model, &message));
                    break;
                }
            }
        }
        if completed && let Some(translation) = translation {
            request.notify(&config, &source, || translation);
        }
    };
    let mut response = Sse::new(stream).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    response
        .headers_mut()
        .insert(header::CONNECTION, HeaderValue::from_static("keep-alive"));
    Ok(response)
}

fn error_event(model: &str, message: &str) -> Event {
    let id = format!(
        "chatcmpl-{}",
        Uuid::new_v4().as_hyphenated().to_string().to_uppercase()
    );
    let created = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    Event::default().data(
        json!({
            "id":id, "created":created,
            "object":"chat.completion.chunk", "model":model, "error":message,
            "choices":[{"index":0,"delta":{"content":message}}]
        })
        .to_string(),
    )
}
