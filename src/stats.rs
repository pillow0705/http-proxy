use parking_lot::RwLock;
use std::sync::Arc;
use std::collections::HashMap;
use chrono::{DateTime, Utc};

#[derive(Debug, Clone)]
pub struct RequestStats {
    pub total_requests: u64,
    pub total_bytes_sent: u64,
    pub total_bytes_received: u64,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub errors: u64,
    pub status_codes: HashMap<u16, u64>,
    pub started_at: DateTime<Utc>,
}

impl Default for RequestStats {
    fn default() -> Self {
        Self {
            total_requests: 0,
            total_bytes_sent: 0,
            total_bytes_received: 0,
            cache_hits: 0,
            cache_misses: 0,
            errors: 0,
            status_codes: HashMap::new(),
            started_at: Utc::now(),
        }
    }
}

pub struct StatsCollector {
    stats: Arc<RwLock<RequestStats>>,
}

impl StatsCollector {
    pub fn new() -> Self {
        Self {
            stats: Arc::new(RwLock::new(RequestStats::default())),
        }
    }

    pub fn record_request(&self, status: u16, bytes_sent: u64, bytes_received: u64, from_cache: bool) {
        let mut stats = self.stats.write();
        stats.total_requests += 1;
        stats.total_bytes_sent += bytes_sent;
        stats.total_bytes_received += bytes_received;

        *stats.status_codes.entry(status).or_insert(0) += 1;

        if from_cache {
            stats.cache_hits += 1;
        } else {
            stats.cache_misses += 1;
        }
    }

    pub fn record_error(&self) {
        let mut stats = self.stats.write();
        stats.errors += 1;
    }

    pub fn get_stats(&self) -> RequestStats {
        self.stats.read().clone()
    }

    pub fn reset(&self) {
        let mut stats = self.stats.write();
        *stats = RequestStats::default();
    }
}

impl Clone for StatsCollector {
    fn clone(&self) -> Self {
        Self {
            stats: Arc::clone(&self.stats),
        }
    }
}
