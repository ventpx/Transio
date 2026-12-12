use crate::{ApiError, ServerConfig, Translation, errors, input, service_tag};
use axum::{
    Json,
    extract::{State, rejection::JsonRejection},
    http::{HeaderValue, header},
    response::{IntoResponse, Response, Sse, sse::Event},
};
use easydict_services::{ChatEvent, query_stream};
use futures_util::StreamExt;
use serde_json::json;
use std::{convert::Infallible, sync::Arc};

pub(super) async fn translate(
    State(config): State<Arc<ServerConfig>>,
    body: Result<Json<Translation>, JsonRejection>,
) -> Result<Response, ApiError> {
    let request = input(body)?;
    request.check()?;
    let provider = config
        .providers
        .get(&request.service_type)
        .ok_or_else(|| errors::unsupported_service(&request.service_type))?;
    let source = request.source().to_owned();
    let target = service_tag(&request.target_language);
    let answer = config
        .first_language
        .as_deref()
        .map(service_tag)
        .unwrap_or(target);
    let stream = query_stream(
        provider,
        &request.text,
        &source,
        target,
        answer,
        request.mode()?,
    )
    .await
    .map_err(ApiError::bad)?;
    let mut upstream = stream.ok_or_else(|| {
        errors::api(&format!(
            "{} is not stream service, which does not support 'streamTranslate'. Please use 'translate' instead.",
            request.service_type
        ))
    })?;
    let stream = async_stream::stream! {
        let mut model = String::new();
        let mut translation = String::new();
        let mut completed = false;
        while let Some(event) = upstream.next().await {
            match event {
                Ok(ChatEvent::Chunk {
                    raw,
                    content,
                    model: name,
                    finished,
                }) => {
                    if let Some(name) = name {
                        model = name;
                    }
                    if let Some(content) = content {
                        translation.push_str(&content);
                    }
                    completed |= finished;
                    yield Ok::<_, Infallible>(Event::default().data(raw));
                }
                Ok(ChatEvent::Done) => {
                    completed = true;
                    break;
                }
                Ok(ChatEvent::Error { raw }) => {
                    completed = false;
                    yield Ok(Event::default().data(raw));
                    break;
                }
                Err(error) => {
                    completed = false;
                    yield Ok(error_event(&model, &error.to_string()));
                    break;
                }
            }
        }
        if completed {
            request.notify(&config, &source, translation);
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
    Event::default().data(
        json!({
            "object":"chat.completion.chunk", "model":model, "error":message,
            "choices":[{"index":0,"delta":{"content":message}}]
        })
        .to_string(),
    )
}
