use crate::probes::Probe;
use crate::types::{MetricResult, MetricValue, ProbeResult, Score};
use crate::utils::metrics::make_metric;
use anyhow::Result;
use async_trait::async_trait;
use std::net::ToSocketAddrs;
use std::time::Instant;
use tokio::net::TcpStream;
use url::Url;

pub struct NetworkProbe;

impl NetworkProbe {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl Probe for NetworkProbe {
    fn name(&self) -> &str { "Network & Transfer" }
    fn category(&self) -> &str { "Network & Transfer" }

    async fn run(&self, url: &str) -> Result<ProbeResult> {
        let start = Instant::now();
        let parsed = Url::parse(url)?;
        let host = parsed.host_str().unwrap_or("").to_string();
        let is_https = parsed.scheme() == "https";
        let port = parsed.port_or_known_default().unwrap_or(if is_https { 443 } else { 80 });

        let mut metrics = Vec::new();

        // DNS Lookup
        let dns_start = Instant::now();
        let addr_str = format!("{}:{}", host, port);
        let resolved = tokio::task::spawn_blocking(move || {
            addr_str.to_socket_addrs().ok().and_then(|mut a| a.next())
        }).await?;
        let dns_ms = dns_start.elapsed().as_secs_f64() * 1000.0;
        metrics.push(make_metric("DNS Lookup", dns_ms, "ms"));

        // TCP Connection Time
        if let Some(addr) = resolved {
            let tcp_start = Instant::now();
            let tcp_result = TcpStream::connect(addr).await;
            let tcp_ms = tcp_start.elapsed().as_secs_f64() * 1000.0;
            if tcp_result.is_ok() {
                metrics.push(make_metric("Connection Time", tcp_ms, "ms"));
            }
        }

        // TLS Handshake
        if is_https {
            if let Some(ms) = measure_tls_handshake(&host, port).await {
                metrics.push(make_metric("TLS Handshake", ms, "ms"));
            }
        }

        // TTFB - multiple requests for consistency
        let mut ttfb_values = Vec::new();
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .build()?;

        for _ in 0..3 {
            let req_start = Instant::now();
            let resp = client.get(url).send().await;
            let ttfb = req_start.elapsed().as_secs_f64() * 1000.0;
            if let Ok(resp) = resp {
                ttfb_values.push(ttfb);

                if ttfb_values.len() == 1 {
                    let version = format!("{:?}", resp.version());
                    metrics.push(MetricResult {
                        name: "HTTP Version".to_string(),
                        value: MetricValue::Text(version),
                        unit: String::new(),
                        score: Score::Good,
                        recommendation: None,
                    });

                    let encoding = resp.headers()
                        .get("content-encoding")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("none")
                        .to_string();
                    let has_compression = encoding != "none";
                    metrics.push(MetricResult {
                        name: "Compression".to_string(),
                        value: MetricValue::Text(encoding),
                        unit: String::new(),
                        score: if has_compression { Score::Good } else { Score::NeedsWork },
                        recommendation: if !has_compression {
                            Some("Enable Brotli or gzip compression to reduce transfer size".to_string())
                        } else {
                            None
                        },
                    });

                    let headers = resp.headers();
                    let has_hsts = headers.contains_key("strict-transport-security");
                    let has_csp = headers.contains_key("content-security-policy");
                    let has_xframe = headers.contains_key("x-frame-options");
                    let sec_count = [has_hsts, has_csp, has_xframe].iter().filter(|&&x| x).count();
                    metrics.push(MetricResult {
                        name: "Security Headers".to_string(),
                        value: MetricValue::Text(format!("{}/3", sec_count)),
                        unit: String::new(),
                        score: if sec_count == 3 { Score::Good } else if sec_count >= 1 { Score::NeedsWork } else { Score::Poor },
                        recommendation: if sec_count < 3 {
                            let mut missing = Vec::new();
                            if !has_hsts { missing.push("HSTS"); }
                            if !has_csp { missing.push("CSP"); }
                            if !has_xframe { missing.push("X-Frame-Options"); }
                            Some(format!("Add missing security headers: {}", missing.join(", ")))
                        } else {
                            None
                        },
                    });

                    if let Some(len) = resp.content_length() {
                        metrics.push(make_metric("Transfer Size", len as f64, "bytes"));
                    }
                }
            }
        }

        if !ttfb_values.is_empty() {
            ttfb_values.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let median = ttfb_values[ttfb_values.len() / 2];
            metrics.insert(0, make_metric("TTFB", median, "ms"));
        }

        let duration_ms = start.elapsed().as_millis();
        Ok(ProbeResult {
            probe_name: self.name().to_string(),
            category: self.category().to_string(),
            metrics,
            duration_ms,
            error: None,
        })
    }
}

async fn measure_tls_handshake(host: &str, port: u16) -> Option<f64> {
    use std::sync::Arc;
    use tokio::net::TcpStream;
    use tokio_rustls::TlsConnector;
    use rustls::ClientConfig;
    use rustls::pki_types::ServerName;

    let mut root_store = rustls::RootCertStore::empty();
    root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());

    let config = ClientConfig::builder()
        .with_root_certificates(root_store)
        .with_no_client_auth();

    let connector = TlsConnector::from(Arc::new(config));
    let server_name: ServerName<'static> = ServerName::try_from(host.to_owned()).ok()?;
    let addr = format!("{}:{}", host, port);
    let stream = TcpStream::connect(&addr).await.ok()?;

    let tls_start = Instant::now();
    let result = connector.connect(server_name, stream).await;
    let tls_ms = tls_start.elapsed().as_secs_f64() * 1000.0;

    result.ok().map(|_| tls_ms)
}
