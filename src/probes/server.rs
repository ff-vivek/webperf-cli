use crate::probes::Probe;
use crate::types::{MetricResult, MetricValue, ProbeResult, Score};
use crate::utils::metrics::{make_metric, score_from_threshold};
use anyhow::Result;
use async_trait::async_trait;
use std::time::Instant;

pub struct ServerProbe;

impl ServerProbe {
    pub fn new() -> Self { Self }
}

#[async_trait]
impl Probe for ServerProbe {
    fn name(&self) -> &str { "Server & Infrastructure" }
    fn category(&self) -> &str { "Server & Infrastructure" }

    async fn run(&self, url: &str) -> Result<ProbeResult> {
        let start = Instant::now();
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;

        let follow_client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()?;

        let mut metrics = Vec::new();

        // Response Time Consistency (5 requests)
        let mut response_times = Vec::new();
        let mut error_count = 0u32;

        for _ in 0..5 {
            let req_start = Instant::now();
            match follow_client.get(url).send().await {
                Ok(resp) => {
                    let ms = req_start.elapsed().as_secs_f64() * 1000.0;
                    response_times.push(ms);
                    if !resp.status().is_success() {
                        error_count += 1;
                    }
                }
                Err(_) => { error_count += 1; }
            }
        }

        if !response_times.is_empty() {
            response_times.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let p50 = response_times[response_times.len() / 2];
            let p95_idx = ((response_times.len() as f64 * 0.95) as usize).min(response_times.len() - 1);
            let p95 = response_times[p95_idx];
            let min = response_times[0];
            let max = response_times[response_times.len() - 1];

            metrics.push(MetricResult {
                name: "Response Time p50".to_string(),
                value: MetricValue::Number(p50),
                unit: "ms".to_string(),
                score: score_from_threshold("Server Response p95", p50),
                recommendation: None,
            });
            metrics.push(make_metric("Server Response p95", p95, "ms"));
            metrics.push(MetricResult {
                name: "Response Time Range".to_string(),
                value: MetricValue::Text(format!("{:.0}ms - {:.0}ms", min, max)),
                unit: String::new(),
                score: if (max - min) > 500.0 { Score::Poor } else if (max - min) > 200.0 { Score::NeedsWork } else { Score::Good },
                recommendation: if (max - min) > 500.0 {
                    Some("High response time variance — investigate server load or cold starts".to_string())
                } else { None },
            });
        }

        let error_rate = (error_count as f64 / 5.0) * 100.0;
        metrics.push(make_metric("Error Rate", error_rate, "%"));

        // Redirect Chain
        let mut redirect_hops = 0u32;
        let mut current_url = url.to_string();
        let mut redirect_chain = Vec::new();

        for _ in 0..10 {
            match client.get(&current_url).send().await {
                Ok(resp) => {
                    if resp.status().is_redirection() {
                        redirect_hops += 1;
                        if let Some(location) = resp.headers().get("location") {
                            let loc = location.to_str().unwrap_or("").to_string();
                            redirect_chain.push(format!("{} → {}", resp.status().as_u16(), loc));
                            current_url = if loc.starts_with('/') {
                                let u = url::Url::parse(&current_url)?;
                                format!("{}://{}{}", u.scheme(), u.host_str().unwrap_or(""), loc)
                            } else {
                                loc
                            };
                        } else { break; }
                    } else { break; }
                }
                Err(_) => break,
            }
        }

        metrics.push(make_metric("Redirect Hops", redirect_hops as f64, "count"));
        if !redirect_chain.is_empty() {
            metrics.push(MetricResult {
                name: "Redirect Chain".to_string(),
                value: MetricValue::Text(redirect_chain.join(" → ")),
                unit: String::new(),
                score: if redirect_hops > 2 { Score::Poor } else if redirect_hops > 1 { Score::NeedsWork } else { Score::Good },
                recommendation: if redirect_hops > 1 {
                    Some("Reduce redirect chain — each hop adds latency".to_string())
                } else { None },
            });
        }

        // Cache Headers
        if let Ok(resp) = follow_client.get(url).send().await {
            let headers = resp.headers();

            let cache_control = headers.get("cache-control")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("none")
                .to_string();
            let has_cache = cache_control != "none";
            metrics.push(MetricResult {
                name: "Cache-Control".to_string(),
                value: MetricValue::Text(cache_control),
                unit: String::new(),
                score: if has_cache { Score::Good } else { Score::NeedsWork },
                recommendation: if !has_cache {
                    Some("Set Cache-Control headers for static resources".to_string())
                } else { None },
            });

            let has_etag = headers.contains_key("etag");
            metrics.push(MetricResult {
                name: "ETag".to_string(),
                value: MetricValue::Bool(has_etag),
                unit: String::new(),
                score: if has_etag { Score::Good } else { Score::NeedsWork },
                recommendation: None,
            });

            let cdn = detect_cdn(headers);
            let has_cdn = cdn.is_some();
            metrics.push(MetricResult {
                name: "CDN".to_string(),
                value: MetricValue::Text(cdn.unwrap_or_else(|| "Not detected".to_string())),
                unit: String::new(),
                score: if has_cdn { Score::Good } else { Score::NeedsWork },
                recommendation: if !has_cdn {
                    Some("Consider using a CDN to reduce latency for global users".to_string())
                } else { None },
            });

            if let Some(xcache) = headers.get("x-cache").and_then(|v| v.to_str().ok()) {
                let is_hit = xcache.to_lowercase().contains("hit");
                metrics.push(MetricResult {
                    name: "CDN Cache".to_string(),
                    value: MetricValue::Text(xcache.to_string()),
                    unit: String::new(),
                    score: if is_hit { Score::Good } else { Score::NeedsWork },
                    recommendation: None,
                });
            }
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

fn detect_cdn(headers: &reqwest::header::HeaderMap) -> Option<String> {
    if headers.contains_key("cf-ray") || headers.get("server").and_then(|v| v.to_str().ok()).unwrap_or("").contains("cloudflare") {
        return Some("Cloudflare".to_string());
    }
    if let Some(via) = headers.get("via").and_then(|v| v.to_str().ok()) {
        if via.contains("cloudfront") { return Some("CloudFront".to_string()); }
        if via.contains("akamai") { return Some("Akamai".to_string()); }
        if via.contains("varnish") { return Some("Varnish/Fastly".to_string()); }
    }
    if headers.contains_key("x-vercel-id") { return Some("Vercel".to_string()); }
    if headers.contains_key("x-served-by") {
        if let Some(v) = headers.get("x-served-by").and_then(|v| v.to_str().ok()) {
            if v.contains("cache-") { return Some("Fastly".to_string()); }
        }
    }
    if let Some(server) = headers.get("server").and_then(|v| v.to_str().ok()) {
        if server.contains("AmazonS3") { return Some("AWS S3".to_string()); }
        if server.contains("gws") || server.contains("Google") { return Some("Google".to_string()); }
        if server.contains("netlify") { return Some("Netlify".to_string()); }
    }
    None
}
