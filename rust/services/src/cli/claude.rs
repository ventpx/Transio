//! ClaudeCodeParser.swift. Error precedence depends on the complete stream,
//! including events received before the final "result" line.
use serde::Deserialize;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Failure {
    NotLoggedIn,
    QuotaExceeded(Option<String>),
    CliError(String),
}

#[derive(Default)]
pub(super) struct State {
    rate_limit: bool,
    authentication: bool,
    quota: Option<String>,
    generic: Option<String>,
}

/// JSONDecoder accepts signed integers and integral decimal/exponent numbers.
/// A decoded float must be strictly inside ±2^63. The exact signed integer
/// minimum is valid when read directly from its integer representation.
#[derive(Deserialize)]
#[serde(try_from = "serde_json::Number")]
struct SwiftInt;

impl TryFrom<serde_json::Number> for SwiftInt {
    type Error = &'static str;

    fn try_from(value: serde_json::Number) -> Result<Self, Self::Error> {
        if value.as_i64().is_some()
            || value.is_f64()
                && value
                    .as_f64()
                    .is_some_and(|n| n.fract() == 0.0 && n.abs() < 9_223_372_036_854_775_808.0)
        {
            Ok(Self)
        } else {
            Err("Expected a signed integer.")
        }
    }
}

#[derive(Deserialize)]
struct Frame {
    #[serde(rename = "type")]
    kind: String,
    result: Option<String>,
    is_error: Option<bool>,
    error: Option<String>,
    event: Option<InnerEvent>,
    message: Option<Message>,
    // Validate the same optional fields as Swift's JSONDecoder. An invalid
    // usage object or cost makes the entire event undecodable.
    #[serde(rename = "usage")]
    _usage: Option<Usage>,
    #[serde(rename = "duration_ms")]
    _duration: Option<SwiftInt>,
    #[serde(rename = "total_cost_usd")]
    _cost: Option<f64>,
}

#[derive(Deserialize)]
struct Usage {
    #[serde(rename = "input_tokens")]
    _input: Option<SwiftInt>,
    #[serde(rename = "output_tokens")]
    _output: Option<SwiftInt>,
    #[serde(rename = "cache_creation_input_tokens")]
    _creation: Option<SwiftInt>,
    #[serde(rename = "cache_read_input_tokens")]
    _read: Option<SwiftInt>,
}

#[derive(Deserialize)]
struct Message {
    content: Option<Vec<Content>>,
}

#[derive(Deserialize)]
struct Content {
    #[serde(rename = "type")]
    kind: String,
    text: Option<String>,
}

#[derive(Deserialize)]
struct InnerEvent {
    #[serde(rename = "type")]
    kind: String,
    delta: Option<Content>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Event {
    Delta(String),
    Finished {
        success: bool,
        result: Option<String>,
    },
    ReportedError,
    Other,
}

fn nonempty(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|s| !s.is_empty())
}

fn auth(message: &str) -> bool {
    let lower = message.to_lowercase();
    [
        "not logged in",
        "please run /login",
        "authentication_failed",
        "authentication failed",
        "unauthorized",
        "not authenticated",
        "invalid api key",
    ]
    .iter()
    .any(|s| lower.contains(s))
}

fn quota(message: &str) -> bool {
    let lower = message.to_lowercase();
    ["rate limit", "quota", "usage limit"]
        .iter()
        .any(|s| lower.contains(s))
}

impl Frame {
    fn error_message(&self) -> Option<&str> {
        if self.kind == "result"
            && self.is_error == Some(true)
            && let Some(text) = nonempty(self.result.as_deref())
        {
            return Some(text);
        }
        let error = nonempty(self.error.as_deref())?;
        let first = self
            .message
            .as_ref()
            .and_then(|msg| msg.content.as_ref())
            .and_then(|content| content.iter().find(|c| c.kind == "text"))
            .and_then(|c| c.text.as_deref());
        Some(nonempty(first).unwrap_or(error))
    }
}

impl State {
    pub(super) fn consume(&mut self, frame: serde_json::Value) -> Event {
        let Ok(event) = serde_json::from_value::<Frame>(frame) else {
            return Event::Other;
        };
        if event.kind == "stream_event"
            && let Some(inner) = &event.event
            && inner.kind == "content_block_delta"
            && let Some(delta) = &inner.delta
            && delta.kind == "text_delta"
        {
            return delta.text.clone().map_or(Event::Other, Event::Delta);
        }
        self.rate_limit |= event.kind == "rate_limit_event";
        let message = event.error_message();
        if self.generic.is_none() {
            self.generic = message.map(str::to_owned);
        }
        for candidate in [message, event.error.as_deref()].into_iter().flatten() {
            self.authentication |= auth(candidate);
            if self.quota.is_none() && quota(candidate) {
                self.quota = Some(message.unwrap_or(candidate).to_owned());
            }
        }
        if event.kind == "result" {
            Event::Finished {
                success: event.is_error == Some(false) && event.error.is_none(),
                result: event.result,
            }
        } else if event.error.is_some() {
            Event::ReportedError
        } else {
            Event::Other
        }
    }

    pub(super) fn resolve(self, stderr: &str) -> Failure {
        if self.rate_limit {
            return Failure::QuotaExceeded(self.quota.or(self.generic));
        }
        if self.authentication {
            return Failure::NotLoggedIn;
        }
        if self.quota.is_some() {
            return Failure::QuotaExceeded(self.quota);
        }
        let cleaned = stderr
            .split('\n')
            .filter(|s| !s.contains("MallocStackLogging"))
            .collect::<Vec<_>>()
            .join("\n");
        let cleaned = cleaned.trim();
        if auth(cleaned) {
            return Failure::NotLoggedIn;
        }
        if quota(cleaned) {
            return Failure::QuotaExceeded(None);
        }
        Failure::CliError(self.generic.unwrap_or_else(|| {
            if cleaned.is_empty() {
                "service.claude_code.cli_error.unknown".to_owned()
            } else {
                cleaned.to_owned()
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn streamed_text_is_never_an_error() {
        let mut state = State::default();
        let frame = json!({
            "type": "stream_event",
            "event": {"type": "content_block_delta", "delta": {"type": "text_delta", "text": "quota"}}
        });
        assert_eq!(state.consume(frame), Event::Delta("quota".into()));
        assert_eq!(state.resolve("oops"), Failure::CliError("oops".into()));
    }

    #[test]
    fn swift_integer_fields_accept_integral_floats_and_reject_fractional_values() {
        for field in [
            "input_tokens",
            "output_tokens",
            "cache_creation_input_tokens",
            "cache_read_input_tokens",
        ] {
            let mut state = State::default();
            state.consume(json!({"type":"assistant", "error":"quota", "usage":{(field): 1.0}}));
            assert_eq!(
                state.resolve(""),
                Failure::QuotaExceeded(Some("quota".into()))
            );
        }
        for value in [
            "3.0",
            "1e3",
            "-0.0",
            "null",
            "-9223372036854775808",
            "9223372036854775807",
        ] {
            let mut state = State::default();
            let value: serde_json::Value = serde_json::from_str(value).unwrap();
            state.consume(json!({"type":"assistant","error":"unauthorized","duration_ms":value}));
            assert_eq!(state.resolve(""), Failure::NotLoggedIn);
        }
        for value in [
            json!(1.5),
            json!(false),
            json!("1"),
            json!(9223372036854775808_u64),
            json!(-9.223372036854776e18),
        ] {
            let mut state = State::default();
            let event = state
                .consume(json!({"type":"assistant","error":"unauthorized","duration_ms":value}));
            assert_eq!(event, Event::Other);
            assert_eq!(state.resolve("other"), Failure::CliError("other".into()));
        }
    }

    #[test]
    fn limits_override_auth_and_stderr() {
        let mut state = State::default();
        state.consume(json!({"type":"assistant","error":"unauthorized"}));
        state.consume(json!({"type":"rate_limit_event"}));
        assert_eq!(
            state.resolve("Not logged in"),
            Failure::QuotaExceeded(Some("unauthorized".into()))
        );
    }
}
