//! Local pipe fixtures exercise the real child lifetime and stream adapter.
//! No installed CLI, credentials, external network, or shell input from users.
use super::*;
use futures_util::StreamExt;

fn fixture(script: &'static str) -> ChatStream {
    let mut command = Command::new("/bin/sh");
    command.env_clear().args(["-c", script]);
    let mut session =
        Session::spawn(Backend::Claude, tempfile::tempdir().unwrap(), command).unwrap();
    session.deadline = Instant::now() + Duration::from_secs(5);
    session.claude("local".into(), "input".repeat(32_768))
}

#[tokio::test]
async fn drains_full_error_pipe_while_sending_prompt() {
    let mut stream = fixture(
        r#"
        /bin/dd if=/dev/zero bs=1024 count=256 >&2
        /bin/cat >/dev/null
        echo '{"type":"result","is_error":false,"result":"words"}'
    "#,
    );
    assert!(matches!(stream.next().await,
        Some(Ok(ChatEvent::Chunk {content: Some(text), ..})) if text=="words"));
    assert!(matches!(stream.next().await, Some(Ok(ChatEvent::Done))));
    assert!(stream.next().await.is_none());
}

#[tokio::test]
async fn categorizes_failure_without_disclosing_child_diagnostics() {
    let mut stream = fixture(
        r#"
        echo 'Not logged in. Private diagnostics.' >&2
        echo '{"type":"rate_limit_event"}'
        echo '{"type":"result","is_error":true,"result":"Private body"}'
        exit 1
    "#,
    );
    assert!(matches!(
        stream.next().await,
        Some(Err(ServiceError::Invalid(
            "Claude Code usage limit reached."
        )))
    ));
    let mut stream = fixture("echo 'Please run /login. Private diagnostics.' >&2; exit 1");
    assert!(matches!(
        stream.next().await,
        Some(Err(ServiceError::Invalid(
            "Sign in to Claude Code before translating."
        )))
    ));
}

#[tokio::test]
async fn refuses_actions_and_earlier_error_followed_by_success() {
    let mut stream = fixture(r#"echo '{"id":7,"method":"ask"}'"#);
    assert!(matches!(
        stream.next().await,
        Some(Err(ServiceError::Invalid(
            "The translation CLI requested an unexpected action."
        )))
    ));
    let mut stream = fixture(
        r#"
        /bin/cat >/dev/null
        echo '{"type":"assistant","error":"cancelled"}'
        echo '{"type":"result","is_error":false,"result":"partial"}'
    "#,
    );
    assert!(matches!(stream.next().await, Some(Err(ServiceError::Cli))));
}

#[tokio::test]
async fn skips_undecodable_stdout_without_losing_errors_or_actions() {
    let mut stream = fixture("echo; echo not-json; echo 'Not logged in' >&2; exit 1");
    assert!(matches!(
        stream.next().await,
        Some(Err(ServiceError::Invalid(
            "Sign in to Claude Code before translating."
        )))
    ));
    let mut stream = fixture(
        r#"
        echo not-json
        echo '{"type":"assistant","error":"quota","usage":{"input_tokens":1.0}}'
        exit 1
    "#,
    );
    assert!(matches!(
        stream.next().await,
        Some(Err(ServiceError::Invalid(
            "Claude Code usage limit reached."
        )))
    ));
    let mut stream = fixture(
        r#"
        echo not-json
        echo '{"type":"assistant","error":"unauthorized","duration_ms":3.0}'
        exit 1
    "#,
    );
    assert!(matches!(
        stream.next().await,
        Some(Err(ServiceError::Invalid(
            "Sign in to Claude Code before translating."
        )))
    ));
    let mut stream = fixture(r#"echo; echo not-json; echo '{"id":7,"method":"ask"}'"#);
    assert!(matches!(
        stream.next().await,
        Some(Err(ServiceError::Invalid(
            "The translation CLI requested an unexpected action."
        )))
    ));
}

#[tokio::test]
async fn skips_invalid_frames_before_valid_translation() {
    let mut stream = fixture(
        r#"
        /bin/cat >/dev/null
        echo
        echo not-json
        echo null
        echo '{"type":"assistant","error":"quota","duration_ms":0.25}'
        echo '{"type":"result","is_error":false,"result":"translated"}'
    "#,
    );
    assert!(matches!(stream.next().await,
        Some(Ok(ChatEvent::Chunk {content: Some(text), ..})) if text=="translated"));
    assert!(matches!(stream.next().await, Some(Ok(ChatEvent::Done))));
}
