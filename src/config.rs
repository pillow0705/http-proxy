use serde::{Deserialize, Serialize};
use std::fs;
use anyhow::Result;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub cache: CacheConfig,
    pub backends: Vec<String>,
    pub load_balancer: LoadBalancerConfig,
    pub pool: PoolConfig,
    pub timeout: TimeoutConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheConfig {
    pub enabled: bool,
    pub max_size_mb: usize,
    pub ttl_seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadBalancerConfig {
    #[serde(default = "default_strategy")]
    pub strategy: String,  // "round_robin", "least_conn", "random"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoolConfig {
    pub max_idle_per_host: usize,
    pub idle_timeout_seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeoutConfig {
    pub connect_seconds: u64,
    pub request_seconds: u64,
}

fn default_strategy() -> String {
    "round_robin".to_string()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            cache: CacheConfig {
                enabled: true,
                max_size_mb: 100,
                ttl_seconds: 3600,
            },
            backends: vec![],
            load_balancer: LoadBalancerConfig {
                strategy: "round_robin".to_string(),
            },
            pool: PoolConfig {
                max_idle_per_host: 10,
                idle_timeout_seconds: 90,
            },
            timeout: TimeoutConfig {
                connect_seconds: 5,
                request_seconds: 30,
            },
        }
    }
}

impl Config {
    pub fn load(path: &str) -> Result<Self> {
        let content = fs::read_to_string(path)?;
        let config: Config = toml::from_str(&content)?;
        Ok(config)
    }

    pub fn save(&self, path: &str) -> Result<()> {
        let content = toml::to_string_pretty(self)?;
        fs::write(path, content)?;
        Ok(())
    }
}
