use parking_lot::RwLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use rand::Rng;

pub trait LoadBalancer: Send + Sync {
    fn select_backend(&self) -> Option<String>;
    fn backends(&self) -> Vec<String>;
}

pub struct RoundRobinBalancer {
    backends: Vec<String>,
    current: AtomicUsize,
}

impl RoundRobinBalancer {
    pub fn new(backends: Vec<String>) -> Self {
        Self {
            backends,
            current: AtomicUsize::new(0),
        }
    }
}

impl LoadBalancer for RoundRobinBalancer {
    fn select_backend(&self) -> Option<String> {
        if self.backends.is_empty() {
            return None;
        }

        let idx = self.current.fetch_add(1, Ordering::Relaxed) % self.backends.len();
        Some(self.backends[idx].clone())
    }

    fn backends(&self) -> Vec<String> {
        self.backends.clone()
    }
}

pub struct RandomBalancer {
    backends: Vec<String>,
}

impl RandomBalancer {
    pub fn new(backends: Vec<String>) -> Self {
        Self { backends }
    }
}

impl LoadBalancer for RandomBalancer {
    fn select_backend(&self) -> Option<String> {
        if self.backends.is_empty() {
            return None;
        }

        let mut rng = rand::thread_rng();
        let idx = rng.gen_range(0..self.backends.len());
        Some(self.backends[idx].clone())
    }

    fn backends(&self) -> Vec<String> {
        self.backends.clone()
    }
}

pub struct LeastConnectionBalancer {
    backends: Arc<RwLock<Vec<(String, usize)>>>,
}

impl LeastConnectionBalancer {
    pub fn new(backends: Vec<String>) -> Self {
        let backends = backends.into_iter().map(|b| (b, 0)).collect();
        Self {
            backends: Arc::new(RwLock::new(backends)),
        }
    }

    pub fn increment(&self, backend: &str) {
        let mut backends = self.backends.write();
        for (b, count) in backends.iter_mut() {
            if b == backend {
                *count += 1;
                break;
            }
        }
    }

    pub fn decrement(&self, backend: &str) {
        let mut backends = self.backends.write();
        for (b, count) in backends.iter_mut() {
            if b == backend && *count > 0 {
                *count -= 1;
                break;
            }
        }
    }
}

impl LoadBalancer for LeastConnectionBalancer {
    fn select_backend(&self) -> Option<String> {
        let backends = self.backends.read();
        if backends.is_empty() {
            return None;
        }

        backends
            .iter()
            .min_by_key(|(_, count)| count)
            .map(|(backend, _)| backend.clone())
    }

    fn backends(&self) -> Vec<String> {
        self.backends.read().iter().map(|(b, _)| b.clone()).collect()
    }
}

pub fn create_balancer(strategy: &str, backends: Vec<String>) -> Arc<dyn LoadBalancer> {
    match strategy {
        "random" => Arc::new(RandomBalancer::new(backends)),
        "least_conn" => Arc::new(LeastConnectionBalancer::new(backends)),
        _ => Arc::new(RoundRobinBalancer::new(backends)),
    }
}
