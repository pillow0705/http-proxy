use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use std::time::Duration;

pub type HttpClient = Client<HttpConnector, http_body_util::Full<bytes::Bytes>>;

pub fn create_http_client(
    max_idle_per_host: usize,
    idle_timeout_seconds: u64,
) -> HttpClient {
    let mut connector = HttpConnector::new();
    connector.set_connect_timeout(Some(Duration::from_secs(5)));
    connector.set_nodelay(true);
    connector.set_keepalive(Some(Duration::from_secs(60)));

    Client::builder(TokioExecutor::new())
        .pool_idle_timeout(Duration::from_secs(idle_timeout_seconds))
        .pool_max_idle_per_host(max_idle_per_host)
        .build(connector)
}
