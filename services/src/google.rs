use crate::{ServiceError, http_error};
use chrono::{DateTime, Local};
use reqwest::{Client, RequestBuilder, StatusCode, header::RETRY_AFTER};
use serde::{Deserialize, de::DeserializeOwned};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime},
};
use tokio::sync::OnceCell;

pub(super) static GOOGLE: Google =
    Google::new("https://translate.googleapis.com/translate_a/single");
const CACHE_CAPACITY: usize = 32;
const CACHE_TTL: Duration = Duration::from_secs(300);

pub(super) struct Google<'a> {
    endpoint: &'a str,
    retry_at: Mutex<Option<DateTime<Local>>>,
    recent: Mutex<VecDeque<Entry>>,
}

struct Entry {
    expires_at: Instant,
    text: String,
    source: String,
    target: String,
    translation: Arc<OnceCell<String>>,
}

#[derive(Deserialize)]
struct GoogleResponse {
    sentences: Vec<Sentence>,
}
#[derive(Deserialize)]
struct Sentence {
    trans: Option<String>,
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

impl<'a> Google<'a> {
    const fn new(endpoint: &'a str) -> Self {
        Self {
            endpoint,
            retry_at: Mutex::new(None),
            recent: Mutex::new(VecDeque::new()),
        }
    }

    fn request(&self, client: &Client, text: &str, source: &str, target: &str) -> RequestBuilder {
        client
            .get(self.endpoint)
            .query(&[("q", text), ("sl", source), ("tl", target), ("dt", "t")])
    }

    fn cooldown(&self) -> Option<DateTime<Local>> {
        self.retry_at
            .lock()
            .unwrap()
            .filter(|until| *until > Local::now())
    }

    // Both operations use the same endpoint, so respect a 429 from either one.
    async fn send<T: DeserializeOwned>(&self, request: RequestBuilder) -> Result<T, ServiceError> {
        if let Some(until) = self.cooldown() {
            return Err(ServiceError::RateLimited(until));
        }
        let response = request
            .query(&[("ie", "UTF-8"), ("client", "gtx")])
            .send()
            .await
            .map_err(http_error)?;
        if response.status() == StatusCode::TOO_MANY_REQUESTS {
            let header = response
                .headers()
                .get(RETRY_AFTER)
                .and_then(|v| v.to_str().ok());
            let until = retry_time(header, SystemTime::now());
            let mut retry_at = self.retry_at.lock().unwrap();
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
            self.request(client, sample, "auto", "en")
                .timeout(Duration::from_secs(4)),
        )
        .await
    }

    // Share concurrent lookups without holding a lock across network I/O.
    // OnceCell leaves failures and cancelled requests available for a later attempt.
    fn slot(&self, text: &str, source: &str, target: &str) -> Arc<OnceCell<String>> {
        if text.len() > 256 {
            return Arc::default();
        }
        let mut recent = self.recent.lock().unwrap();
        let now = Instant::now();
        recent.retain(|entry| entry.expires_at > now);
        if let Some(entry) = recent
            .iter()
            .find(|e| e.text == text && e.source == source && e.target == target)
        {
            return entry.translation.clone();
        }
        // Blocked lookups must not evict successful entries.
        if self.cooldown().is_some() {
            return Arc::default();
        }
        let translation = Arc::new(OnceCell::new());
        recent.truncate(CACHE_CAPACITY - 1);
        recent.push_front(Entry {
            expires_at: now + CACHE_TTL,
            text: text.to_owned(),
            source: source.to_owned(),
            target: target.to_owned(),
            translation: translation.clone(),
        });
        translation
    }

    pub(super) async fn translate(
        &self,
        client: &Client,
        text: &str,
        source: &str,
        target: &str,
    ) -> Result<String, ServiceError> {
        self.slot(text, source, target)
            .get_or_try_init(|| async {
                let request = self
                    .request(client, text, source, target)
                    .query(&[("dj", "1")])
                    .timeout(Duration::from_secs(15));
                let response: GoogleResponse = self.send(request).await?;
                let result: String = response
                    .sentences
                    .into_iter()
                    .filter_map(|sentence| sentence.trans)
                    .collect();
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
        io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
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

    #[test]
    fn short_queries_are_bounded_and_expire() {
        let google = Google::new("unused");
        let slot = |text: &str| google.slot(text, "en", "zh-CN");
        let first = slot("hello");
        assert!(!Arc::ptr_eq(&first, &google.slot("hello", "fr", "zh-CN")));
        google.recent.lock().unwrap().back_mut().unwrap().expires_at = Instant::now();
        assert!(!Arc::ptr_eq(&first, &slot("hello")));
        let long = "a".repeat(257);
        assert!(!Arc::ptr_eq(&slot(&long), &slot(&long)));
        for i in 0..40 {
            slot(&i.to_string());
        }
        assert_eq!(google.recent.lock().unwrap().len(), 32);
    }

    #[tokio::test]
    async fn coalesces_queries_and_pauses_both_operations_after_429() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!(
            "http://{}/translate_a/single",
            listener.local_addr().unwrap()
        );
        let google = Google::new(&url);
        let client = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(2))
            .build()
            .unwrap();
        let server = tokio::spawn(async move {
            let mut requests = vec![];
            for response in [
                "200 OK\r\n\r\n{\"sentences\":[{\"trans\":\"你好\"}]}",
                "429 Too Many Requests\r\nRetry-After: 90\r\n\r\n",
                "200 OK\r\n\r\n{\"sentences\":[{\"trans\":\"bonjour\"}]}",
            ] {
                let (stream, _) = listener.accept().await.unwrap();
                let mut reader = BufReader::new(stream);
                let mut line = String::new();
                reader.read_line(&mut line).await.unwrap();
                requests.push(line);
                loop {
                    let mut header = String::new();
                    if reader.read_line(&mut header).await.unwrap() == 0 || header == "\r\n" {
                        break;
                    }
                }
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
        let Err(ServiceError::RateLimited(until)) = query("fr").await else {
            panic!("expected 429")
        };
        assert!(until > Local::now() + chrono::Duration::seconds(80));
        assert!(
            matches!(google.detect(&client, "test").await, Err(ServiceError::RateLimited(t)) if t == until)
        );
        assert!(matches!(query("fr").await, Err(ServiceError::RateLimited(t)) if t == until));
        assert_eq!(query("zh-CN").await.unwrap(), "你好");
        *google.retry_at.lock().unwrap() = Some(Local::now() - chrono::Duration::seconds(1));
        assert_eq!(query("fr").await.unwrap(), "bonjour");
        let requests = server.await.unwrap();
        assert!(requests[0].contains("tl=zh-CN"));
        assert!(requests[1].contains("tl=fr"));
        assert_eq!(requests[1], requests[2]);
    }
}
