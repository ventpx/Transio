mod claude;
use claude::{Failure, State};

pub fn parse_claude_code_error(stdout: String, stderr: String) -> Result<Vec<String>, String> {
    let mut state = State::default();
    for line in stdout.split('\n').filter(|s| !s.is_empty()) {
        if let Ok(frame) = serde_json::from_str(line) {
            state.consume(frame);
        }
    }
    Ok(match state.resolve(&stderr) {
        Failure::NotLoggedIn => vec!["notLoggedIn".into()],
        Failure::QuotaExceeded(message) => std::iter::once("quotaExceeded".to_owned())
            .chain(message)
            .collect(),
        Failure::CliError(message) => vec!["cliError".into(), message],
    })
}
