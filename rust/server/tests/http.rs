use easydict_server::{ServerConfig, serve};
use reqwest::{Client, StatusCode, header::HOST};
use serde_json::{Value, json};
use std::{
    path::Path,
    sync::{Arc, Mutex},
};
use tokio::{net::TcpListener, sync::oneshot};

#[tokio::test]
async fn loopback_routes_share_a_dictionary_and_release_the_port_on_shutdown() {
    let dictionary = Path::new(env!("CARGO_MANIFEST_DIR")).join("../mdict/verification/sample.mdx");
    let completed = Arc::new(Mutex::new(Vec::new()));
    let capture = Arc::clone(&completed);
    let config = ServerConfig {
        dictionaries: vec![dictionary],
        on_translation: Some(Arc::new(move |event| {
            capture.lock().unwrap().push(event.translation)
        })),
        ..ServerConfig::default()
    };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel();
    let task = tokio::spawn(serve(listener, config, async {
        let _ = stopped.await;
    }));
    let base = format!("http://{address}");
    let client = Client::builder().no_proxy().build().unwrap();
    assert_eq!(
        client
            .get(&base)
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
        "Hello, Welcome to Easydict server!"
    );
    let result = client.post(format!("{base}/translate")).json(&json!({
        "serviceType":"MDict","text":"books","sourceLanguage":"en","targetLanguage":"zh-Hans","queryType":2
    })).send().await.unwrap();
    assert_eq!(result.status(), StatusCode::OK);
    assert_eq!(
        result.json::<Value>().await.unwrap(),
        json!({"translatedText":"","sourceLanguage":"en"})
    );
    assert_eq!(
        completed.lock().unwrap().as_slice(),
        ["<p>书</p>\n<p>Volume</p>"]
    );

    for (header, value) in [
        (HOST.as_str(), "other.example"),
        ("origin", "https://other.example"),
        ("sec-fetch-site", "cross-site"),
    ] {
        let response = client
            .get(&base)
            .header(header, value)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{header}");
    }
    let bad = client
        .post(format!("{base}/translate"))
        .json(&json!({"text":"book"}))
        .send()
        .await
        .unwrap();
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
    assert_eq!(bad.json::<Value>().await.unwrap()["error"], true);
    let detection = client
        .post(format!("{base}/detect"))
        .json(&json!({"text":"hello world"}))
        .send()
        .await
        .unwrap();
    assert_eq!(
        detection.json::<Value>().await.unwrap(),
        json!({"sourceLanguage":"en"})
    );

    drop(client);
    stop.send(()).unwrap();
    task.await.unwrap().unwrap();
    TcpListener::bind(address).await.unwrap();
}

#[cfg(target_os = "macos")]
#[tokio::test]
#[ignore = "requires an active macOS dictionary with a dictionary headword"]
async fn named_apple_dictionary_respects_the_requested_filter_and_preserves_html() {
    let active = easydict_platform::apple_dictionary_entries("dictionary", None).unwrap();
    let name = &active
        .first()
        .expect("Enable an English dictionary")
        .dictionary;
    let expected =
        easydict_platform::apple_dictionary_entries("dictionary", Some(std::slice::from_ref(name)))
            .unwrap();
    let config = ServerConfig {
        apple_dictionary: true,
        ..Default::default()
    };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/translate", listener.local_addr().unwrap());
    let (stop, stopped) = oneshot::channel();
    let task = tokio::spawn(serve(listener, config, async {
        let _ = stopped.await;
    }));
    let client = Client::builder().no_proxy().build().unwrap();
    let request = |names: Value| {
        client
            .post(&url)
            .json(&json!({
                "serviceType":"AppleDictionary","text":"dictionary","sourceLanguage":"en",
                "targetLanguage":"zh-Hans","queryType":2,"appleDictionaryNames":names
            }))
            .send()
    };
    let response = request(json!([name]))
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert!(!expected.is_empty());
    assert_eq!(
        response["translatedText"],
        expected
            .iter()
            .map(|e| e.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert_eq!(
        response["HTMLStrings"],
        json!(expected.iter().map(|e| &e.html).collect::<Vec<_>>())
    );
    for names in [json!([]), json!(["nonexistent dictionary"])] {
        assert_eq!(
            request(names).await.unwrap().status(),
            StatusCode::BAD_REQUEST
        );
    }
    drop(client);
    stop.send(()).unwrap();
    task.await.unwrap().unwrap();
}
