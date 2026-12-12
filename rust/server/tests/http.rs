use reqwest::{Client, StatusCode, header::HOST};
use serde_json::{Value, json};
use std::{
    path::Path,
    sync::{Arc, Mutex},
};
use tokio::{net::TcpListener, sync::oneshot};
use transio_server::{ServerConfig, serve};

#[tokio::test]
async fn loopback_routes_share_a_dictionary_and_release_the_port_on_shutdown() {
    let dictionary =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../mdict/tests/fixtures/sample.mdx");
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
        "Hello, Welcome to Transio server!"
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
    let active = transio_platform::apple_dictionary_entries("dictionary", None).unwrap();
    let name = &active
        .first()
        .expect("Enable an English dictionary")
        .dictionary;
    let expected =
        transio_platform::apple_dictionary_entries("dictionary", Some(std::slice::from_ref(name)))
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

#[tokio::test]
async fn vapor_checks_service_and_transport_before_dispatch() {
    use transio_services::Provider;
    let mut config = ServerConfig::default();
    config.providers.insert("Youdao".into(), Provider::Youdao);
    config.providers.insert(
        "Ollama".into(),
        Provider::Ollama {
            base_url: "http://127.0.0.1:1".into(),
            model: "local".into(),
        },
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (stop, stopped) = oneshot::channel();
    let task = tokio::spawn(serve(listener, config, async {
        let _ = stopped.await;
    }));
    let client = Client::builder().no_proxy().build().unwrap();
    for (route, service, detail) in [
        ("translate", "MissingService", "MissingService"),
        ("streamTranslate", "MissingService", "MissingService"),
        (
            "translate",
            "Ollama",
            "Please use 'streamTranslate instead.",
        ),
        (
            "streamTranslate",
            "Youdao",
            "Please use 'translate' instead.",
        ),
        (
            "streamTranslate",
            "MDict",
            "Please use 'translate' instead.",
        ),
    ] {
        let response = client
            .post(format!("{base}/{route}"))
            .json(&json!({
                "text":"", "queryType":17, "targetLanguage":"en", "serviceType":service,
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let body = response.json::<Value>().await.unwrap();
        assert_eq!(body["error"], true);
        assert!(body["reason"].as_str().unwrap().ends_with(detail), "{body}");
    }
    for (route, body, detail) in [
        ("detect", json!({"text": ""}), "detectText cannot be nil"),
        ("detect", json!({"text": null}), "found null value instead."),
        ("detect", json!({"text": 2}), "found number instead."),
        ("detect", json!({"text": []}), "found an array instead."),
        ("detect", json!({"text": {}}), "found a dictionary instead."),
        ("detect", json!({"text": true}), "found bool instead."),
        (
            "ocr",
            json!({"imageData": "??!"}),
            "Data is not valid Base64.",
        ),
    ] {
        let response = client
            .post(format!("{base}/{route}"))
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let body = response.json::<Value>().await.unwrap();
        assert!(body["reason"].as_str().unwrap().ends_with(detail), "{body}");
    }
    for (flags, detail) in [
        (json!(1.0), "MissingService"),
        (json!(null), "MissingService"),
        (json!(-1), "Number -1 is not representable in Swift."),
        (json!(1.5), "Number 1.5 is not representable in Swift."),
        (
            json!("1"),
            "Expected to decode UInt but found a string instead.",
        ),
        (
            json!(false),
            "Expected to decode UInt but found bool instead.",
        ),
    ] {
        let response = client
            .post(format!("{base}/translate"))
            .json(&json!({
                "text": "word", "queryType": flags, "targetLanguage": "en",
                "serviceType": "MissingService"
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let body = response.json::<Value>().await.unwrap();
        assert!(body["reason"].as_str().unwrap().contains(detail), "{body}");
    }
    let wrong_method = client.get(format!("{base}/ocr")).send().await.unwrap();
    assert_eq!(wrong_method.status(), StatusCode::NOT_FOUND);
    assert!(!wrong_method.headers().contains_key("allow"));
    assert_eq!(
        wrong_method.json::<Value>().await.unwrap(),
        json!({"error":true, "reason":"Not Found"})
    );
    stop.send(()).unwrap();
    task.await.unwrap().unwrap();
}

#[tokio::test]
async fn vapor_content_decoding_and_route_normalization() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (stop, stopped) = oneshot::channel();
    let task = tokio::spawn(serve(listener, ServerConfig::default(), async {
        let _ = stopped.await;
    }));
    let client = Client::builder().no_proxy().build().unwrap();
    let json = "application/json";
    let form = "application/x-www-form-urlencoded";
    for (path, media, input, status, detail) in [
        ("/detect", "", "{}", 415, "without a content type"),
        (
            "/streamTranslate",
            "application/xml",
            "{}",
            415,
            "media type 'application/xml'",
        ),
        ("/translate", json, "", 422, "Unprocessable Entity"),
        ("//translate//", json, "{}", 400, "No such key 'text'"),
        (
            "/ocr/",
            json,
            r#"{"imageData":null}"#,
            400,
            "expected type 'Data'",
        ),
        (
            "/ocr",
            json,
            r#"{"imageData":"dGVzdA=="}"#,
            400,
            "ocr image cannot be nil",
        ),
        ("/detect", "text/plain", "word", 400, "Plaintext decoding"),
        ("/detect", json, "{", 400, "Unexpected end of file"),
        (
            "/detect",
            json,
            "{{",
            400,
            "Unexpected character '{' around line 1, column 2.",
        ),
        (
            "/detect",
            json,
            "{{",
            400,
            "NSJSONSerializationErrorIndex=2",
        ),
        (
            "/detect",
            json,
            "{invalid",
            400,
            "Unexpected character 'i' around line 1, column 3.",
        ),
        (
            "/detect",
            json,
            "not json",
            400,
            "in expected null value around line 1, column 2",
        ),
        ("/detect", json, r#"["ok"]"#, 400, "Dictionary<String, Any>"),
        (
            "/detect",
            form,
            "foo=bar",
            400,
            "No String was found at 'text'",
        ),
        (
            "/translate",
            json,
            r#"{"text":"a","targetLanguage":"en","serviceType":"MissingService","appleDictionaryNames":[10]}"#,
            400,
            "appleDictionaryNames.Index 0",
        ),
        (
            "/translate",
            json,
            r#"{"text":"","sourceLanguage":"en","targetLanguage":"zh-Hans","serviceType":"MDict","queryType":3}"#,
            400,
            "MDict",
        ),
    ] {
        let mut req = client.post(format!("{base}{path}")).body(input);
        if !media.is_empty() {
            req = req.header("content-type", media);
        }
        let response = req.send().await.unwrap();
        assert_eq!(response.status(), status, "{path} {input}");
        let body = response.json::<Value>().await.unwrap();
        assert!(body["reason"].as_str().unwrap().contains(detail), "{body}");
    }
    for (media, input) in [
        (form, "text=hello+world"),
        (json, r#"{"text":"hello world","text":null,}"#),
    ] {
        let response = client
            .post(format!("{base}/detect/?foo=bar"))
            .header("content-type", media)
            .body(input)
            .send()
            .await
            .unwrap();
        assert_eq!(
            response.json::<Value>().await.unwrap(),
            json!({"sourceLanguage":"en"})
        );
    }
    let cross_origin = client
        .post(format!("{base}//detect//"))
        .header("origin", "https://other.example")
        .json(&json!({"text":"hello"}))
        .send()
        .await
        .unwrap();
    assert_eq!(cross_origin.status(), StatusCode::FORBIDDEN);
    stop.send(()).unwrap();
    task.await.unwrap().unwrap();
}
