mod events;
use events::{Update, accepts_thread, update};
use serde_json::{Value, json};

pub fn event(input: String, require: bool) -> Result<Vec<String>, String> {
    let Ok(frame) = serde_json::from_str::<Value>(&input) else {
        return Ok(Vec::new());
    };
    let Some(method) = frame["method"].as_str() else {
        return Ok(Vec::new());
    };
    Ok(match update(method, &frame["params"], "active", require) {
        Update::Text(text) => vec!["text".into(), text.to_owned()],
        Update::Tool => vec!["tool".into()],
        Update::Ignore => Vec::new(),
    })
}

pub fn isolated(
    id: String,
    ephemeral: bool,
    network: bool,
    sandbox: String,
    policy: String,
) -> Result<bool, String> {
    Ok(accepts_thread(&json!({
        "thread": {"id":id, "ephemeral":ephemeral},
        "sandbox": {"networkAccess":network, "type":sandbox},
        "approvalPolicy":policy
    })))
}
