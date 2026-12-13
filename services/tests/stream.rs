use std::time::Duration;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    sync::{mpsc, oneshot},
    time::timeout,
};
use transio_services::{Provider, translate_progressively};

async fn endpoint() -> (Provider, TcpListener) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let provider = Provider::OpenAi {
        endpoint: format!(
            "http://{}/v1/chat/completions",
            listener.local_addr().unwrap()
        ),
        model: "fixture".into(),
        api_key: String::new(),
    };
    (provider, listener)
}

async fn read_request(listener: TcpListener) -> (TcpStream, serde_json::Value) {
    let (socket, _) = listener.accept().await.unwrap();
    let mut reader = BufReader::new(socket);
    let mut line = String::new();
    let mut length = 0;
    loop {
        line.clear();
        assert_ne!(reader.read_line(&mut line).await.unwrap(), 0);
        if line == "\r\n" {
            break;
        }
        if let Some(len) = line.to_ascii_lowercase().strip_prefix("content-length: ") {
            length = len.trim().parse().unwrap();
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["stream"], true);
    (reader.into_inner(), json)
}

async fn receive_request(listener: TcpListener) -> TcpStream {
    let (mut socket, _) = read_request(listener).await;
    socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nConnection: close\r\n\r\n").await.unwrap();
    socket
}

const FIRST: &str =
    "data: {\"model\":\"fixture\",\"choices\":[{\"delta\":{\"content\":\"你\"}}]}\r\n\r\n";
const LAST: &str = "data: {\"choices\":[{\"delta\":{\"content\":\"好\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";

#[tokio::test]
async fn first_delta_precedes_completion_and_utf8_can_span_tcp_writes() {
    let (provider, listener) = endpoint().await;
    let (release, released) = oneshot::channel();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let server = tokio::spawn(async move {
        let mut socket = receive_request(listener).await;
        let split = FIRST.find('你').unwrap() + 1;
        socket.write_all(&FIRST.as_bytes()[..split]).await.unwrap();
        tokio::task::yield_now().await;
        socket.write_all(&FIRST.as_bytes()[split..]).await.unwrap();
        released.await.unwrap();
        socket.write_all(LAST.as_bytes()).await.unwrap();
    });
    let query = tokio::spawn(async move {
        translate_progressively(&provider, "hello", "en", "zh-CN", |delta| {
            tx.send(delta.to_owned()).unwrap();
        })
        .await
    });
    assert_eq!(
        timeout(Duration::from_secs(5), rx.recv())
            .await
            .unwrap()
            .as_deref(),
        Some("你")
    );
    release.send(()).unwrap();
    assert_eq!(query.await.unwrap().unwrap().text, "你好");
    assert_eq!(rx.recv().await.as_deref(), Some("好"));
    server.await.unwrap();
}

#[tokio::test]
async fn cancelling_closes_the_upstream_connection_before_another_token() {
    let (provider, listener) = endpoint().await;
    let (tx, mut rx) = mpsc::unbounded_channel();
    let server = tokio::spawn(async move {
        let mut socket = receive_request(listener).await;
        socket.write_all(FIRST.as_bytes()).await.unwrap();
        let mut buf = [0; 1];
        let closed = socket.read(&mut buf).await;
        assert!(matches!(closed, Ok(0)) || closed.is_err());
    });
    let query = tokio::spawn(async move {
        translate_progressively(&provider, "hello", "en", "zh-CN", |_| {
            tx.send(()).unwrap();
        })
        .await
    });
    timeout(Duration::from_secs(5), rx.recv())
        .await
        .unwrap()
        .unwrap();
    query.abort();
    assert!(matches!(query.await, Err(error) if error.is_cancelled()));
    timeout(Duration::from_secs(5), server)
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn truncated_malformed_and_provider_errors_do_not_complete_the_translation() {
    for tail in [
        "",
        "data: []\n\n",
        "data: {\"error\":{\"message\":\"provider detail\"}}\n\n",
    ] {
        let (provider, listener) = endpoint().await;
        let server = tokio::spawn(async move {
            let mut socket = receive_request(listener).await;
            socket.write_all(FIRST.as_bytes()).await.unwrap();
            socket.write_all(tail.as_bytes()).await.unwrap();
        });
        let mut partial = String::new();
        let result =
            translate_progressively(&provider, "hello", "en", "zh-CN", |s| partial.push_str(s))
                .await;
        assert_eq!(partial, "你");
        assert!(result.is_err());
        server.await.unwrap();
    }
}

#[tokio::test]
async fn custom_vision_handles_json_streams_and_explicit_rejections() {
    use transio_services::{PROFILES, ServiceError, vision_ocr};
    let profile = PROFILES.iter().find(|p| p.custom_endpoint()).unwrap();
    let image = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../platform/tests/fixtures/english.png");
    for (status, content_type, body) in [
        (
            "200 OK",
            "application/json",
            r#"{"choices":[{"message":{"content":"Hello"}}]}"#,
        ),
        (
            "200 OK",
            "text/event-stream",
            "data: {\"choices\":[{\"delta\":{\"content\":\"Hello\"}}]}\n\ndata: [DONE]\n\n",
        ),
        (
            "400 Bad Request",
            "application/json",
            r#"{"error":{"message":"Model does not support images"}}"#,
        ),
        (
            "200 OK",
            "text/event-stream",
            "data: {\"error\":{\"message\":\"unsupported image input\"}}\n\n",
        ),
    ] {
        let (_, listener) = endpoint().await;
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let provider = profile.provider("new-model", &url, "");
        let server = tokio::spawn(async move {
            let (mut socket, request) = read_request(listener).await;
            assert_eq!(request["model"], "new-model");
            let content = &request["messages"][0]["content"];
            assert_eq!(content[0]["type"], "text");
            assert!(
                content[1]["image_url"]["url"]
                    .as_str()
                    .unwrap()
                    .starts_with("data:image/png;base64,")
            );
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nConnection: close\r\n\r\n{body}"
            );
            socket.write_all(response.as_bytes()).await.unwrap();
        });
        let result = timeout(
            Duration::from_secs(5),
            vision_ocr(&provider, &image, "auto"),
        )
        .await
        .unwrap();
        server.await.unwrap();
        if body.contains("Hello") {
            assert_eq!(result.unwrap(), "Hello");
        } else {
            assert!(matches!(result, Err(ServiceError::UnsupportedImage)));
        }
    }
}
