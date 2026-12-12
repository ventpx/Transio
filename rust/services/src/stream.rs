//! SSE transport shared by the desktop query and the localhost API.
use crate::{Provider, ServiceError, Translation, http_error, stream_request, translate_detailed};
use eventsource_stream::Eventsource;
use futures_util::{Stream, StreamExt};
use reqwest::{RequestBuilder, header};
use serde_json::Value;
use std::pin::Pin;

pub enum ChatEvent {
    Chunk {
        /// Upstream JSON, including model-specific fields, for HTTP relay.
        raw: String,
        content: Option<String>,
        model: Option<String>,
        finished: bool,
    },
    Error {
        raw: String,
    },
    Done,
}

pub type ChatStream = Pin<Box<dyn Stream<Item = Result<ChatEvent, ServiceError>> + Send>>;

/// Start an OpenAI-compatible request and decode complete SSE frames. Dropping
/// the returned stream closes its response body without waiting for another token.
pub async fn open_chat_stream(request: RequestBuilder) -> Result<ChatStream, ServiceError> {
    let response = request.send().await.map_err(http_error)?;
    if !response.status().is_success() {
        return Err(ServiceError::Status(response.status()));
    }
    let is_sse = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|media| media.trim().eq_ignore_ascii_case("text/event-stream"));
    if !is_sse {
        return Err(ServiceError::Invalid(
            "The service did not return an event stream.",
        ));
    }

    let stream = async_stream::try_stream! {
        let mut received = 0usize;
        let bytes = response.bytes_stream().map(move |chunk| {
            let chunk = chunk.map_err(http_error)?;
            received = received.saturating_add(chunk.len());
            if received > 32 * 1024 * 1024 {
                return Err(ServiceError::Invalid("The service stream exceeded 32 MiB."));
            }
            Ok(chunk)
        });
        let mut events = bytes.eventsource();
        let mut finished = false;
        while let Some(event) = events.next().await {
            let event = event.map_err(|error| match error {
                eventsource_stream::EventStreamError::Transport(error) => error,
                _ => ServiceError::Response,
            })?;
            if event.data.trim() == "[DONE]" {
                yield ChatEvent::Done;
                return;
            }
            let value: Value = serde_json::from_str(&event.data).map_err(|_| ServiceError::Response)?;
            if !value.is_object() {
                Err(ServiceError::Response)?;
            }
            if value.get("error").is_some_and(|error| !error.is_null()) {
                yield ChatEvent::Error { raw: event.data };
                return;
            }
            let choices = value["choices"].as_array().ok_or(ServiceError::Response)?;
            // A usage-only chunk can follow the last choice.
            let choice = choices.iter().find(|c| c["index"].as_u64().unwrap_or(0) == 0);
            let content = choice.and_then(|c| c["delta"]["content"].as_str()).map(str::to_owned);
            let finish = choice.is_some_and(|c| c["finish_reason"].is_string());
            finished |= finish;
            yield ChatEvent::Chunk {
                raw: event.data, model: value["model"].as_str().map(str::to_owned), content, finished: finish,
            };
        }
        if !finished {
            Err(ServiceError::Invalid("The service closed its stream before the translation finished."))?;
        }
    };
    Ok(Box::pin(stream))
}

/// Deliver translation text as it arrives. Other providers return their normal
/// detailed result in one request. Dropping the future stops local processing.
pub async fn translate_progressively(
    provider: &Provider,
    text: &str,
    source: &str,
    target: &str,
    mut on_delta: impl FnMut(&str),
) -> Result<Translation, ServiceError> {
    let Some(request) = stream_request(provider, text, source, target)? else {
        return translate_detailed(provider, text, source, target).await;
    };
    let mut stream = open_chat_stream(request).await?;
    let mut text = String::new();
    while let Some(event) = stream.next().await {
        match event? {
            ChatEvent::Chunk {
                content: Some(delta),
                ..
            } => {
                text.push_str(&delta);
                on_delta(&delta);
            }
            ChatEvent::Error { .. } => return Err(ServiceError::Response),
            ChatEvent::Done => break,
            _ => {}
        }
    }
    if text.trim().is_empty() {
        return Err(ServiceError::NoTranslation);
    }
    Ok(Translation {
        text,
        dictionary_entry: None,
    })
}
