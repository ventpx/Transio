//! Exercise the full localhost relay against an isolated upstream SSE server.
use axum::{Router, http::header::CONTENT_TYPE, routing::post};
use easydict_server::{ServerConfig, serve};
use easydict_services::Provider;
use serde_json::{Value, json};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::{net::TcpListener, sync::oneshot};

#[tokio::test]
async fn error_chunks_use_configured_model_and_do_not_forward_upstream_details() {
    let secret = "sensitive-provider-detail";
    let error = format!(
        "data: {}\n\n",
        json!({"error":{"message":secret}, "debug":secret})
    );
    let delta = "data: {\"model\":\"upstream\",\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n";
    for events in [
        error.clone(),
        format!("{delta}{error}"),
        "data: not-json\n\n".into(),
    ] {
        let upstream = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!(
            "http://{}/v1/chat/completions",
            upstream.local_addr().unwrap()
        );
        let app = Router::new().route(
            "/v1/chat/completions",
            post(move || async move { ([(CONTENT_TYPE, "text/event-stream")], events) }),
        );
        let mock = tokio::spawn(async move { axum::serve(upstream, app).await.unwrap() });
        let mut config = ServerConfig::default();
        config.providers.insert(
            "OpenAI".into(),
            Provider::OpenAi {
                endpoint,
                model: "configured".into(),
                api_key: String::new(),
            },
        );
        config.on_translation = Some(std::sync::Arc::new(|_| {
            panic!("failed streams must not be saved")
        }));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/streamTranslate", listener.local_addr().unwrap());
        let (stop, stopped) = oneshot::channel();
        let server = tokio::spawn(serve(listener, config, async {
            let _ = stopped.await;
        }));
        let start = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let response = reqwest::Client::builder().no_proxy().build().unwrap()
            .post(url).json(&json!({
                "text":"book", "sourceLanguage":"en", "targetLanguage":"zh-Hans", "serviceType":"OpenAI",
            })).send().await.unwrap().error_for_status().unwrap();
        assert!(
            response.headers()[CONTENT_TYPE]
                .to_str()
                .unwrap()
                .starts_with("text/event-stream")
        );
        let body = response.text().await.unwrap();
        assert!(!body.contains(secret));
        let last = body
            .lines()
            .filter_map(|s| s.strip_prefix("data: "))
            .next_back()
            .unwrap();
        let chunk: Value = serde_json::from_str(last).unwrap();
        let id = chunk["id"]
            .as_str()
            .unwrap()
            .strip_prefix("chatcmpl-")
            .unwrap();
        assert_eq!(uuid::Uuid::parse_str(id).unwrap().get_version_num(), 4);
        assert!(chunk["created"].as_u64().unwrap() >= start);
        assert_eq!(chunk["model"], "configured");
        assert_eq!(chunk["object"], "chat.completion.chunk");
        assert_eq!(chunk["choices"][0]["index"], 0);
        assert!(chunk["error"].is_string());
        assert_eq!(chunk["choices"][0]["delta"]["content"], chunk["error"]);
        stop.send(()).unwrap();
        server.await.unwrap().unwrap();
        mock.abort();
    }
}
