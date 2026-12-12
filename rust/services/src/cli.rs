use crate::{ServiceError, prompts, translation_prompt};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

/// Stateless, text-only Claude Code invocation. Start in an empty directory,
/// disable built-in and MCP tools, skills and hooks, and feed query text over
/// stdin (never a shell command). Cancellation kills the child.
pub(super) async fn claude_code(
    model: &str,
    text: &str,
    from: &str,
    to: &str,
) -> Result<String, ServiceError> {
    let directory = tempfile::tempdir()
        .map_err(|_| ServiceError::Invalid("Could not create a private working directory."))?;
    let mut command = Command::new("claude");
    command.args([
        "--safe-mode",
        "--print",
        "--output-format",
        "json",
        "--tools",
        "",
        "--strict-mcp-config",
        "--mcp-config",
        r#"{"mcpServers":{}}"#,
        "--setting-sources",
        "",
        "--settings",
        r#"{"disableAllHooks":true}"#,
        "--disable-slash-commands",
        "--no-chrome",
        "--no-session-persistence",
        "--system-prompt",
        prompts::SYSTEM,
    ]);
    if !model.is_empty() {
        command.args(["--model", model]);
    }
    let mut child = command
        .current_dir(directory.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| {
            ServiceError::Invalid(
                "Could not start the Claude Code executable. Install it and sign in first.",
            )
        })?;
    let prompt = translation_prompt(text, from, to);
    let mut stdin = child.stdin.take().ok_or(ServiceError::Cli)?;
    let output = tokio::time::timeout(Duration::from_secs(90), async move {
        let input = async move {
            stdin.write_all(prompt.as_bytes()).await?;
            stdin.shutdown().await
        };
        // Drain the child's stdout while it reads large inputs.
        let ((), output) = tokio::try_join!(input, child.wait_with_output())?;
        Ok::<_, std::io::Error>(output)
    })
    .await
    .map_err(|_| ServiceError::Timeout)?
    .map_err(|_| ServiceError::Cli)?;
    if !output.status.success() {
        return Err(ServiceError::Cli);
    }
    #[derive(serde::Deserialize)]
    struct Answer {
        is_error: bool,
        result: String,
    }
    let result: Answer =
        serde_json::from_slice(&output.stdout).map_err(|_| ServiceError::Response)?;
    if result.is_error {
        return Err(ServiceError::Cli);
    }
    Ok(result.result)
}
