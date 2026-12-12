//! Protocol validation shared with Easydict's CLIACPParser and CodexMCPIsolation.
use serde_json::Value;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Update<'a> {
    Text(&'a str),
    Tool,
    Ignore,
}

/// Ignore unrelated sessions and all non-visible content (e.g. reasoning).
pub(super) fn update<'a>(
    method: &str,
    params: &'a Value,
    session: &str,
    require_id: bool,
) -> Update<'a> {
    if method != "session/update" || session.is_empty() || params["sessionId"] != session {
        return Update::Ignore;
    }
    let data = &params["update"];
    match data["sessionUpdate"].as_str() {
        Some("tool_call" | "tool_call_update") => Update::Tool,
        Some("agent_message_chunk") => {
            if require_id && data["messageId"].as_str().is_none_or(str::is_empty) {
                return Update::Ignore;
            }
            let content = &data["content"];
            if content.get("type").is_some_and(|t| t != "text") {
                return Update::Ignore;
            }
            content["text"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map_or(Update::Ignore, Update::Text)
        }
        _ => Update::Ignore,
    }
}

pub(super) fn accepts_thread(response: &Value) -> bool {
    response["thread"]["id"]
        .as_str()
        .is_some_and(|v| !v.is_empty())
        && response["thread"]["ephemeral"] == true
        && response["sandbox"]["type"] == "readOnly"
        && response["sandbox"]["networkAccess"] == false
        && response["approvalPolicy"] == "never"
}
