use crate::recent::Recent;
use crate::{ServiceError, http_error};
use chrono::{DateTime, Local};
use reqwest::header::HeaderValue;
use reqwest::{Client, RequestBuilder, StatusCode, header::RETRY_AFTER};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, SystemTime},
};

const ENDPOINT: &str = "https://translation.googleapis.com/language/translate/v2";

pub(super) struct Google<'a> {
    endpoint: &'a str,
    key: HeaderValue,
    state: Arc<Account>,
}

struct Account {
    fingerprint: [u8; 32],
    retry_at: Mutex<Option<DateTime<Local>>>,
    recent: Recent<String>,
}

pub(super) fn account(key: &str) -> Result<Google<'static>, ServiceError> {
    static LAST: Mutex<Option<Arc<Account>>> = Mutex::new(None);
    let key = key.trim();
    if key.is_empty() {
        return Err(ServiceError::Invalid(
            "Enter your Google Cloud Translation API key.",
        ));
    }
    let mut header = HeaderValue::from_str(key)
        .map_err(|_| ServiceError::Invalid("Invalid Google Cloud Translation API key."))?;
    header.set_sensitive(true);
    let fingerprint = Sha256::digest(key.as_bytes()).into();
    let mut last = LAST.lock().unwrap();
    if last.as_ref().is_some_and(|a| a.fingerprint != fingerprint) {
        *last = None;
    }
    let state = last.get_or_insert_with(|| {
        Arc::new(Account {
            fingerprint,
            retry_at: Mutex::new(None),
            recent: Recent::new(),
        })
    });
    Ok(Google {
        endpoint: ENDPOINT,
        key: header,
        state: Arc::clone(state),
    })
}

fn retry_time(header: Option<&str>, now: SystemTime) -> DateTime<Local> {
    let delay = header
        .and_then(|value| {
            value.parse().ok().map(Duration::from_secs).or_else(|| {
                httpdate::parse_http_date(value)
                    .ok()?
                    .duration_since(now)
                    .ok()
            })
        })
        .unwrap_or(Duration::from_secs(30));
    // A malformed header must not overflow the clock or disable the service indefinitely.
    (now + delay.clamp(Duration::from_secs(1), Duration::from_secs(86400))).into()
}

impl Google<'_> {
    fn cooldown(&self) -> Option<DateTime<Local>> {
        self.state
            .retry_at
            .lock()
            .unwrap()
            .filter(|until| *until > Local::now())
    }

    // Translation and detection share the project quota.
    async fn send<T: DeserializeOwned>(&self, request: RequestBuilder) -> Result<T, ServiceError> {
        if let Some(until) = self.cooldown() {
            return Err(ServiceError::RateLimited(until));
        }
        let response = request
            .header("x-goog-api-key", self.key.clone())
            .send()
            .await
            .map_err(http_error)?;
        if response.status() == StatusCode::TOO_MANY_REQUESTS {
            let header = response
                .headers()
                .get(RETRY_AFTER)
                .and_then(|v| v.to_str().ok());
            let until = retry_time(header, SystemTime::now());
            let mut retry_at = self.state.retry_at.lock().unwrap();
            let until = retry_at.unwrap_or(until).max(until);
            *retry_at = Some(until);
            return Err(ServiceError::RateLimited(until));
        }
        if !response.status().is_success() {
            return Err(ServiceError::Status(response.status()));
        }
        response.json().await.map_err(http_error)
    }

    pub(super) async fn detect(
        &self,
        client: &Client,
        sample: &str,
    ) -> Result<serde_json::Value, ServiceError> {
        self.send(
            client
                .post(format!("{}/detect", self.endpoint))
                .json(&json!({"q":sample}))
                .timeout(Duration::from_secs(4)),
        )
        .await
    }

    pub(super) async fn translate(
        &self,
        client: &Client,
        text: &str,
        source: &str,
        target: &str,
    ) -> Result<String, ServiceError> {
        self.state
            .recent
            .slot(text, source, target, self.cooldown().is_some())
            .get_or_try_init(|| async {
                let mut body = json!({"q": text, "target": target, "format": "text"});
                if source != "auto" {
                    body["source"] = json!(source);
                }
                let response: Value = self
                    .send(
                        client
                            .post(self.endpoint)
                            .json(&body)
                            .timeout(Duration::from_secs(15)),
                    )
                    .await?;
                let result = response["data"]["translations"][0]["translatedText"]
                    .as_str()
                    .ok_or(ServiceError::NoTranslation)?
                    .to_owned();
                if result.trim().is_empty() {
                    return Err(ServiceError::NoTranslation);
                }
                Ok(result)
            })
            .await
            .cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{
        io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
        net::TcpListener,
    };

    #[test]
    fn retry_after_supports_seconds_dates_and_missing_headers() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let later = now + Duration::from_secs(90);
        let date = httpdate::fmt_http_date(later);
        for value in ["90", &date] {
            assert_eq!(SystemTime::from(retry_time(Some(value), now)), later);
        }
        for value in [None, Some("bad")] {
            assert_eq!(
                SystemTime::from(retry_time(value, now)),
                now + Duration::from_secs(30)
            );
        }
    }

    #[tokio::test]
    async fn coalesces_queries_and_pauses_both_operations_after_429() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!(
            "http://{}/language/translate/v2",
            listener.local_addr().unwrap()
        );
        assert!(account("  ").is_err());
        let mut google = account(" test-key ").unwrap();
        assert!(google.key.is_sensitive());
        google.endpoint = &url;
        let client = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(2))
            .build()
            .unwrap();
        let server = tokio::spawn(async move {
            let mut requests = vec![];
            for response in [
                "200 OK\r\n\r\n{\"data\":{\"translations\":[{\"translatedText\":\"你好\"}]}}",
                "200 OK\r\n\r\n{\"data\":{\"detections\":[[{\"language\":\"en\"}]]}}",
                "429 Too Many Requests\r\nRetry-After: 90\r\n\r\n",
                "200 OK\r\n\r\n{\"data\":{\"translations\":[{\"translatedText\":\"bonjour\"}]}}",
            ] {
                let (stream, _) = listener.accept().await.unwrap();
                let mut reader = BufReader::new(stream);
                let mut line = String::new();
                reader.read_line(&mut line).await.unwrap();
                assert!(line.starts_with("POST /language/translate/v2"));
                assert!(!line.contains('?'));
                let mut length = None;
                let mut authorized = false;
                loop {
                    let mut header = String::new();
                    if reader.read_line(&mut header).await.unwrap() == 0 || header == "\r\n" {
                        break;
                    }
                    if let Some((name, value)) = header.split_once(':') {
                        match name.to_ascii_lowercase().as_str() {
                            "content-length" => {
                                length = Some(value.trim().parse::<usize>().unwrap())
                            }
                            "x-goog-api-key" => authorized = value.trim() == "test-key",
                            _ => (),
                        }
                    }
                }
                assert!(authorized);
                let mut body = vec![0; length.unwrap()];
                reader.read_exact(&mut body).await.unwrap();
                requests.push((line, serde_json::from_slice::<Value>(&body).unwrap()));
                reader
                    .get_mut()
                    .write_all(format!("HTTP/1.0 {response}").as_bytes())
                    .await
                    .unwrap();
            }
            requests
        });
        let query = |target| google.translate(&client, "hello", "en", target);
        let (a, b) = tokio::join!(query("zh-CN"), query("zh-CN"));
        assert_eq!(a.unwrap(), "你好");
        assert_eq!(b.unwrap(), "你好");
        assert_eq!(
            google.detect(&client, "hello").await.unwrap()["data"]["detections"][0][0]["language"],
            "en"
        );
        let Err(ServiceError::RateLimited(until)) = query("fr").await else {
            panic!("expected 429")
        };
        assert!(until > Local::now() + chrono::Duration::seconds(80));
        assert!(
            matches!(google.detect(&client, "test").await, Err(ServiceError::RateLimited(t)) if t == until)
        );
        assert!(matches!(query("fr").await, Err(ServiceError::RateLimited(t)) if t == until));
        assert_eq!(query("zh-CN").await.unwrap(), "你好");
        assert!(account("other-key").unwrap().cooldown().is_none());
        *google.state.retry_at.lock().unwrap() = Some(Local::now() - chrono::Duration::seconds(1));
        assert_eq!(
            google
                .translate(&client, "hello", "auto", "fr")
                .await
                .unwrap(),
            "bonjour"
        );
        let requests = server.await.unwrap();
        assert_eq!(
            requests[0].1,
            json!({"q":"hello","source":"en","target":"zh-CN","format":"text"})
        );
        assert!(requests[1].0.contains("/detect "));
        assert_eq!(requests[1].1, json!({"q":"hello"}));
        assert_eq!(requests[2].1["target"], "fr");
        assert!(requests[3].1.get("source").is_none());
    }
}
