use anyhow::{anyhow, Result};
use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode, Uri};
use hyper_util::rt::TokioIo;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::net::TcpListener;
use tracing::{debug, error, info, warn};

use crate::cache::{make_cache_key, CachedResponse, ResponseCache};
use crate::config::Config;
use crate::load_balancer::{create_balancer, LoadBalancer};
use crate::pool::{create_http_client, HttpClient};
use crate::stats::StatsCollector;

pub struct ProxyService {
    client: HttpClient,
    cache: ResponseCache,
    load_balancer: Option<Arc<dyn LoadBalancer>>,
    stats: StatsCollector,
    config: Config,
}

impl ProxyService {
    pub fn new(config: Config) -> Result<Self> {
        let client = create_http_client(
            config.pool.max_idle_per_host,
            config.pool.idle_timeout_seconds,
        );

        let cache = ResponseCache::new(
            config.cache.max_size_mb,
            config.cache.ttl_seconds,
            config.cache.enabled,
        );

        let load_balancer = if !config.backends.is_empty() {
            Some(create_balancer(
                &config.load_balancer.strategy,
                config.backends.clone(),
            ))
        } else {
            None
        };

        let stats = StatsCollector::new();

        Ok(Self {
            client,
            cache,
            load_balancer,
            stats,
            config,
        })
    }

    pub async fn serve(self, addr: SocketAddr) -> Result<()> {
        let listener = TcpListener::bind(addr).await?;
        let service = Arc::new(self);

        loop {
            let (stream, remote_addr) = listener.accept().await?;
            let service = Arc::clone(&service);

            tokio::spawn(async move {
                let io = TokioIo::new(stream);

                let service_fn = service_fn(move |req| {
                    let service = Arc::clone(&service);
                    async move { service.handle_request(req, remote_addr).await }
                });

                if let Err(e) = http1::Builder::new()
                    .serve_connection(io, service_fn)
                    .await
                {
                    error!("Error serving connection from {}: {}", remote_addr, e);
                }
            });
        }
    }

    async fn handle_request(
        &self,
        mut req: Request<Incoming>,
        client_addr: SocketAddr,
    ) -> Result<Response<Full<Bytes>>> {
        let start = Instant::now();
        let method = req.method().clone();
        let uri = req.uri().clone();
        let cache_key = make_cache_key(method.as_str(), &uri.to_string());

        debug!(
            "Request from {}: {} {}",
            client_addr,
            method,
            uri
        );

        // Check cache
        if let Some(cached) = self.cache.get(&cache_key) {
            info!(
                "Cache hit: {} {} ({}ms)",
                method,
                uri,
                start.elapsed().as_millis()
            );

            let mut response = Response::builder().status(cached.status);

            for (key, value) in &cached.headers {
                response = response.header(key, value);
            }

            response = response.header("X-Cache", "HIT");

            let body = Full::new(cached.body.clone());
            self.stats.record_request(
                cached.status,
                cached.body.len() as u64,
                0,
                true,
            );

            return Ok(response.body(body).unwrap());
        }

        // Determine target URI
        let target_uri = self.build_target_uri(&uri)?;

        // Update request URI
        *req.uri_mut() = target_uri.clone();

        // Remove hop-by-hop headers
        Self::sanitize_request_headers(req.headers_mut());

        // Forward request
        let response = match tokio::time::timeout(
            Duration::from_secs(self.config.timeout.request_seconds),
            self.client.request(req),
        )
        .await
        {
            Ok(Ok(res)) => res,
            Ok(Err(e)) => {
                error!("Backend request failed: {}", e);
                self.stats.record_error();
                return Ok(Response::builder()
                    .status(StatusCode::BAD_GATEWAY)
                    .body(Full::new(Bytes::from("Bad Gateway")))
                    .unwrap());
            }
            Err(_) => {
                error!("Backend request timeout");
                self.stats.record_error();
                return Ok(Response::builder()
                    .status(StatusCode::GATEWAY_TIMEOUT)
                    .body(Full::new(Bytes::from("Gateway Timeout")))
                    .unwrap());
            }
        };

        let status = response.status();
        let headers = response.headers().clone();

        // Collect body
        let body_bytes = match response.into_body().collect().await {
            Ok(collected) => collected.to_bytes(),
            Err(e) => {
                error!("Failed to read response body: {}", e);
                self.stats.record_error();
                return Ok(Response::builder()
                    .status(StatusCode::BAD_GATEWAY)
                    .body(Full::new(Bytes::from("Failed to read response")))
                    .unwrap());
            }
        };

        // Cache if applicable
        if ResponseCache::is_cacheable(status.as_u16(), method.as_str()) {
            let cached_response = CachedResponse {
                status: status.as_u16(),
                headers: headers
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("").to_string()))
                    .collect(),
                body: body_bytes.clone(),
                cached_at: Instant::now(),
                ttl: Duration::from_secs(self.config.cache.ttl_seconds),
            };
            self.cache.put(cache_key, cached_response);
        }

        // Build response
        let mut response_builder = Response::builder().status(status);

        for (key, value) in headers.iter() {
            if !Self::is_hop_by_hop_header(key.as_str()) {
                response_builder = response_builder.header(key, value);
            }
        }

        response_builder = response_builder.header("X-Cache", "MISS");
        response_builder = response_builder.header("X-Proxy", "http-proxy/0.1.0");

        let elapsed = start.elapsed();
        info!(
            "Proxied: {} {} -> {} ({}ms, {} bytes)",
            method,
            uri,
            status,
            elapsed.as_millis(),
            body_bytes.len()
        );

        self.stats.record_request(
            status.as_u16(),
            body_bytes.len() as u64,
            0,
            false,
        );

        Ok(response_builder.body(Full::new(body_bytes)).unwrap())
    }

    fn build_target_uri(&self, original_uri: &Uri) -> Result<Uri> {
        // If load balancer is configured, use it
        if let Some(ref balancer) = self.load_balancer {
            if let Some(backend) = balancer.select_backend() {
                let path_and_query = original_uri
                    .path_and_query()
                    .map(|pq| pq.as_str())
                    .unwrap_or("/");

                let target = format!("{}{}", backend.trim_end_matches('/'), path_and_query);
                return target.parse().map_err(|e| anyhow!("Invalid URI: {}", e));
            }
        }

        // Otherwise, pass through the original URI
        Ok(original_uri.clone())
    }

    fn sanitize_request_headers(headers: &mut hyper::HeaderMap) {
        let hop_by_hop = [
            "connection",
            "keep-alive",
            "proxy-authenticate",
            "proxy-authorization",
            "te",
            "trailer",
            "transfer-encoding",
            "upgrade",
        ];

        for header in &hop_by_hop {
            headers.remove(*header);
        }
    }

    fn is_hop_by_hop_header(name: &str) -> bool {
        matches!(
            name.to_lowercase().as_str(),
            "connection"
                | "keep-alive"
                | "proxy-authenticate"
                | "proxy-authorization"
                | "te"
                | "trailer"
                | "transfer-encoding"
                | "upgrade"
        )
    }
}
