//! A small per-provider cache for short translations. Never persist user input.
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::OnceCell;

const CACHE_CAPACITY: usize = 32;
const CACHE_TTL: Duration = Duration::from_secs(300);

struct Entry<T> {
    expires_at: Instant,
    text: String,
    source: String,
    target: String,
    translation: Arc<OnceCell<T>>,
}

pub(super) struct Recent<T>(Mutex<VecDeque<Entry<T>>>);

impl<T> Recent<T> {
    pub(super) const fn new() -> Self {
        Self(Mutex::new(VecDeque::new()))
    }

    // Share concurrent lookups without holding a lock across network I/O.
    // OnceCell leaves failures and cancelled requests available for a later attempt.
    pub(super) fn slot(
        &self,
        text: &str,
        source: &str,
        target: &str,
        blocked: bool,
    ) -> Arc<OnceCell<T>> {
        if text.len() > 256 {
            return Arc::default();
        }
        let mut recent = self.0.lock().unwrap();
        let now = Instant::now();
        recent.retain(|entry| entry.expires_at > now);
        if let Some(entry) = recent
            .iter()
            .find(|e| e.text == text && e.source == source && e.target == target)
        {
            return entry.translation.clone();
        }
        // Blocked lookups must not evict successful entries.
        if blocked {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn short_queries_are_bounded_and_expire() {
        let recent = Recent::<String>::new();
        let slot = |text: &str| recent.slot(text, "en", "zh-CN", false);
        let first = slot("hello");
        assert!(!Arc::ptr_eq(
            &first,
            &recent.slot("hello", "fr", "zh-CN", false)
        ));
        recent.0.lock().unwrap().back_mut().unwrap().expires_at = Instant::now();
        assert!(!Arc::ptr_eq(&first, &slot("hello")));
        let long = "a".repeat(257);
        assert!(!Arc::ptr_eq(&slot(&long), &slot(&long)));
        for i in 0..40 {
            slot(&i.to_string());
        }
        assert_eq!(recent.0.lock().unwrap().len(), 32);
    }

    #[tokio::test]
    async fn identical_requests_share_success_but_retry_errors() {
        let recent = Recent::new();
        let slot = || recent.slot("word", "en", "zh-CN", false);
        let a = slot();
        let b = slot();
        assert_eq!(
            a.get_or_try_init(|| async { Err("offline") }).await,
            Err("offline")
        );
        let calls = std::cell::Cell::new(0);
        let fetch = || async {
            calls.set(calls.get() + 1);
            tokio::task::yield_now().await;
            Ok::<_, &str>("单词")
        };
        let (one, two) = tokio::join!(a.get_or_try_init(fetch), b.get_or_try_init(fetch));
        assert_eq!(one, Ok(&"单词"));
        assert_eq!(one, two);
        assert_eq!(calls.get(), 1);
        assert!(recent.slot("word", "en", "fr", false).get().is_none());
    }
}
