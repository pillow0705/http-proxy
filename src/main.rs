use anyhow::Result;
use clap::Parser;
use std::net::SocketAddr;
use tracing::{info, warn};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

mod cache;
mod config;
mod load_balancer;
mod pool;
mod proxy;
mod stats;

use crate::config::Config;
use crate::proxy::ProxyService;

/// Production-grade HTTP/HTTPS proxy server
#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// Configuration file path
    #[arg(short, long, default_value = "proxy.toml")]
    config: String,

    /// Listen address
    #[arg(short, long, default_value = "127.0.0.1:8080")]
    listen: String,

    /// Enable verbose logging
    #[arg(short, long)]
    verbose: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();

    // Initialize tracing
    let filter = if args.verbose {
        "http_proxy=debug,tower_http=debug"
    } else {
        "http_proxy=info"
    };

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| filter.into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    // Load configuration
    let config = Config::load(&args.config).unwrap_or_else(|e| {
        warn!("Failed to load config from {}: {}. Using defaults.", args.config, e);
        Config::default()
    });

    info!("Starting HTTP Proxy Server");
    info!("Listen address: {}", args.listen);
    info!("Cache enabled: {}", config.cache.enabled);
    info!("Max cache size: {} MB", config.cache.max_size_mb);
    info!("Backend servers: {:?}", config.backends);

    let addr: SocketAddr = args.listen.parse()?;
    let service = ProxyService::new(config)?;

    info!("Proxy server listening on {}", addr);
    service.serve(addr).await?;

    Ok(())
}
