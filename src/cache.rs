use bytes::Bytes;
use lru::LruCache;
use parking_lot::RwLock;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tracing::debug;

#[derive(Clone)]
pub struct CachedResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Bytes,
    pub cached_at: Instant,
    pub ttl: Duration,
}

impl CachedResponse {
    pub fn is_expired(&self) -> bool {
        self.cached_at.elapsed() > self.ttl
    }
}

pub struct ResponseCache {
    cache: Arc<RwLock<LruCache<String, CachedResponse>>>,
    ttl: Duration,
    enabled: bool,
}

impl ResponseCache {
    pub fn new(max_size_mb: usize, ttl_seconds: u64, enabled: bool) -> Self {
        // Estimate ~1000 entries per MB (rough approximation)
        let capacity = NonZeroUsize::new((max_size_mb * 1000).max(1)).unwrap();

        Self {
            cache: Arc::new(RwLock::new(LruCache::new(capacity))),
            ttl: Duration::from_secs(ttl_seconds),
            enabled,
        }
    }

    pub fn get(&self, key: &str) -> Option<CachedResponse> {
        if !self.enabled {
            return None;
        }

        let mut cache = self.cache.write();
        if let Some(entry) = cache.get(key) {
            if !entry.is_expired() {
                debug!("Cache HIT: {}", key);
                return Some(entry.clone());
            } else {
                debug!("Cache EXPIRED: {}", key);
                cache.pop(key);
            }
        } else {
            debug!("Cache MISS: {}", key);
        }
        None
    }

    pub fn put(&self, key: String, response: CachedResponse) {
        if !self.enabled {
            return;
        }

        debug!("Cache PUT: {}", key);
        let mut cache = self.cache.write();
        cache.put(key, response);
    }

    pub fn clear(&self) {
        let mut cache = self.cache.write();
        cache.clear();
        debug!("Cache cleared");
    }

    pub fn size(&self) -> usize {
        self.cache.read().len()
    }

    pub fn is_cacheable(status: u16, method: &str) -> bool {
        // Only cache successful GET requests
        method == "GET" && (status == 200 || status == 203 || status == 206 || status == 300 || status == 301)
    }
}

pub fn make_cache_key(method: &str, uri: &str) -> String {
    format!("{}:{}", method, uri)
}
