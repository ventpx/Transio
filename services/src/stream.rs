//! SSE transport shared by the desktop query and the localhost API.
use crate::{
    Provider, QueryMode, ServiceError, Translation, http_error, request_for_mode, translate_mode,
};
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

impl ChatEvent {
    /// Convert non-OpenAI text deltas to the JSON shape used by Vapor.
    pub(crate) fn text(model: &str, delta: &str) -> Self {
        let raw = serde_json::json!({"object":"chat.completion.chunk","model":model,
            "choices":[{"index":0,"delta":{"content":delta}}]})
        .to_string();
        Self::Chunk {
            raw,
            content: Some(delta.to_owned()),
            model: Some(model.to_owned()),
            finished: false,
        }
    }
}

pub type ChatStream = Pin<Box<dyn Stream<Item = Result<ChatEvent, ServiceError>> + Send>>;

/// Start an OpenAI-compatible request and decode complete SSE frames. Dropping
/// the returned stream closes its response body without waiting for another token.
pub async fn open_chat_stream(request: RequestBuilder) -> Result<ChatStream, ServiceError> {
    let response = request.send().await.map_err(http_error)?;
    if !response.status().is_success() {
        return Err(ServiceError::Status(response.status()));
    }
    decode_stream(response)
}

pub(crate) fn decode_stream(response: reqwest::Response) -> Result<ChatStream, ServiceError> {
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
        let mut anthropic = None;
        while let Some(event) = events.next().await {
            let event = event.map_err(|error| match error {
                eventsource_stream::EventStreamError::Transport(error) => error,
                _ => ServiceError::Response,
            })?;
            if event.data.trim() == "[DONE]" {
                yield ChatEvent::Done;
                return;
            }
            let mut value: Value =
                serde_json::from_str(&event.data).map_err(|_| ServiceError::Response)?;
            if !value.is_object() {
                Err(ServiceError::Response)?;
            }
            if value.get("error").is_some_and(|error| !error.is_null()) {
                yield ChatEvent::Error { raw: event.data };
                return;
            }
            if value["type"] == "message_start" {
                anthropic = Some(
                    value["message"]["model"]
                        .as_str()
                        .ok_or(ServiceError::Response)?
                        .to_owned(),
                );
                continue;
            }
            if let Some(model) = &anthropic {
                match value["type"].as_str() {
                    Some("content_block_delta") if value["delta"]["type"] == "text_delta" => {
                        let delta = value["delta"]["text"]
                            .as_str()
                            .ok_or(ServiceError::Response)?;
                        yield ChatEvent::text(model, delta);
                    }
                    Some("message_stop") => {
                        yield ChatEvent::Done;
                        return;
                    }
                    Some(
                        "ping"
                        | "content_block_start"
                        | "content_block_stop"
                        | "content_block_delta"
                        | "message_delta",
                    ) => {}
                    _ => Err(ServiceError::Response)?,
                }
                continue;
            }
            if value["type"] == "ping" {
                continue;
            }
            let choices = value.get_mut("choices").and_then(Value::as_array_mut).ok_or(ServiceError::Response)?;
            // A usage-only chunk can follow the last choice.
            let choice = choices
                .iter_mut()
                .find(|c| c["index"].as_u64().unwrap_or(0) == 0);
            let finish = choice.as_ref().is_some_and(|c| c["finish_reason"].is_string());
            let content = choice.and_then(|c| take_string(c.get_mut("delta")?, "content"));
            let model = take_string(&mut value, "model");
            drop(value);
            finished |= finish;
            yield ChatEvent::Chunk {
                raw: event.data,
                model,
                content,
                finished: finish,
            };
        }
        if !finished {
            Err(ServiceError::Invalid(
                "The service closed its stream before the translation finished.",
            ))?;
        }
    };
    Ok(Box::pin(stream))
}

fn take_string(value: &mut Value, key: &str) -> Option<String> {
    match value.get_mut(key)?.take() {
        Value::String(text) => Some(text),
        _ => None,
    }
}

/// Deliver translation text as it arrives. Other providers return their normal
/// detailed result in one request. Dropping the future stops local processing.
pub async fn translate_progressively(
    provider: &Provider,
    text: &str,
    source: &str,
    target: &str,
    on_delta: impl FnMut(&str),
) -> Result<Translation, ServiceError> {
    translate_query(
        provider,
        text,
        source,
        target,
        QueryMode::Translation,
        on_delta,
    )
    .await
}

/// Resolve the chosen mode into a stream shared by the desktop and HTTP API.
pub async fn query_stream(
    provider: &Provider,
    text: &str,
    source: &str,
    target: &str,
    answer: &str,
    mode: QueryMode,
) -> Result<Option<ChatStream>, ServiceError> {
    if let Provider::Named { profile, model, .. } = provider
        && let crate::catalog::Api::Cli(backend) = profile.api
    {
        let (from, to) = crate::validate(text, source, target)?;
        return crate::cli::stream(
            backend,
            model,
            crate::query_messages(mode, text, from, to, answer),
        )
        .map(Some);
    }
    let Some(request) = request_for_mode(provider, text, source, target, answer, mode)? else {
        return Ok(None);
    };
    open_chat_stream(request).await.map(Some)
}

pub async fn translate_query(
    provider: &Provider,
    text: &str,
    source: &str,
    target: &str,
    mode: QueryMode,
    on_delta: impl FnMut(&str),
) -> Result<Translation, ServiceError> {
    translate_query_with_answer(provider, text, source, target, target, mode, on_delta).await
}

/// The answer preference controls headings and explanations independently
/// of the selected destination language (for example, Chinese grammar notes
/// over an English translation).
pub async fn translate_query_with_answer(
    provider: &Provider,
    text: &str,
    source: &str,
    target: &str,
    answer: &str,
    mode: QueryMode,
    on_delta: impl FnMut(&str),
) -> Result<Translation, ServiceError> {
    let Some(stream) = query_stream(provider, text, source, target, answer, mode).await? else {
        return translate_mode(provider, text, source, target, mode).await;
    };
    collect(stream, on_delta).await
}

pub(crate) async fn collect(
    mut stream: ChatStream,
    mut on_delta: impl FnMut(&str),
) -> Result<Translation, ServiceError> {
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
