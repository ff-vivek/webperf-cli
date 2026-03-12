use crate::probes::Probe;
use crate::warm;
use crate::types::{MetricResult, MetricValue, ProbeResult, Score};
use crate::utils::metrics::make_metric;
use anyhow::Result;
use async_trait::async_trait;
use chromiumoxide::browser::{Browser, BrowserConfig};
use futures::StreamExt;
use std::collections::HashMap;
use std::time::Instant;
use url::Url;

pub struct ThirdPartyProbe;

impl ThirdPartyProbe {
    pub fn new() -> Self { Self }
}

#[derive(Debug)]
struct ThirdPartyDomain {
    domain: String,
    request_count: u32,
    total_size: f64,
    total_time: f64,
    resource_types: Vec<String>,
}

#[async_trait]
impl Probe for ThirdPartyProbe {
    fn name(&self) -> &str { "Third-Party Impact" }
    fn category(&self) -> &str { "Third-Party Analysis" }
    fn timeout_secs(&self) -> u64 { 60 }

    async fn run(&self, url: &str) -> Result<ProbeResult> {
        let start = Instant::now();
        let page_host = Url::parse(url)?.host_str().unwrap_or("").to_string();
        let page_domain = extract_domain(&page_host);

        let user_data = tempfile::tempdir()?;
        let (mut browser, mut handler) = Browser::launch(
            BrowserConfig::builder()
                .no_sandbox()
                .arg("--disable-gpu")
                .arg("--headless=new")
                .user_data_dir(user_data.path())
                .window_size(1920, 1080)
                .build()
                .map_err(|e| anyhow::anyhow!("{}", e))?,
        ).await?;

        let handle = tokio::spawn(async move {
            while let Some(_event) = handler.next().await {}
        });

        let page = browser.new_page("about:blank").await?;

        // Collect all resource timings
        page.evaluate(r#"
            window.__3pData = [];
            new PerformanceObserver((list) => {
                for (const entry of list.getEntries()) {
                    window.__3pData.push({
                        name: entry.name,
                        initiatorType: entry.initiatorType,
                        transferSize: entry.transferSize || 0,
                        duration: entry.duration,
                        startTime: entry.startTime,
                        responseEnd: entry.responseEnd
                    });
                }
            }).observe({type: 'resource', buffered: true});
        "#).await.ok();

        // Warm mode: pre-load to fill cache
        if warm::is_enabled() {
            warm::notify_warming(self.name());
            page.goto(url).await?;
            tokio::time::sleep(std::time::Duration::from_secs(7)).await;
            page.goto("about:blank").await?;
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }

        // Load page (baseline or cached)
        page.goto(url).await?;
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;

        // Get baseline load time
        let baseline_load = page.evaluate(r#"
            performance.timing.loadEventEnd - performance.timing.navigationStart
        "#).await;
        let baseline_load_ms = baseline_load
            .ok()
            .and_then(|r| r.value().and_then(|v| v.as_f64()))
            .unwrap_or(0.0);

        // Collect 3P resource data
        let data_json = page.evaluate("JSON.stringify(window.__3pData || [])").await;

        let mut domains: HashMap<String, ThirdPartyDomain> = HashMap::new();
        let mut all_3p_entries = Vec::new();

        if let Ok(result) = data_json {
            if let Some(json_str) = result.value().and_then(|v| v.as_str()) {
                if let Ok(entries) = serde_json::from_str::<Vec<serde_json::Value>>(json_str) {
                    for entry in &entries {
                        let name = entry.get("name").and_then(|v| v.as_str()).unwrap_or("");
                        let resource_type = entry.get("initiatorType").and_then(|v| v.as_str()).unwrap_or("other");
                        let size = entry.get("transferSize").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        let duration = entry.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0);

                        if let Ok(parsed) = Url::parse(name) {
                            let host = parsed.host_str().unwrap_or("").to_string();
                            let domain = extract_domain(&host);

                            if domain != page_domain && !domain.is_empty() {
                                all_3p_entries.push((name.to_string(), size, duration));

                                let entry = domains.entry(domain.clone()).or_insert(ThirdPartyDomain {
                                    domain,
                                    request_count: 0,
                                    total_size: 0.0,
                                    total_time: 0.0,
                                    resource_types: Vec::new(),
                                });
                                entry.request_count += 1;
                                entry.total_size += size;
                                entry.total_time += duration;
                                if !entry.resource_types.contains(&resource_type.to_string()) {
                                    entry.resource_types.push(resource_type.to_string());
                                }
                            }
                        }
                    }
                }
            }
        }

        browser.close().await?;
        handle.abort();

        let mut metrics = Vec::new();

        let total_3p_requests: u32 = domains.values().map(|d| d.request_count).sum();
        let total_3p_size: f64 = domains.values().map(|d| d.total_size).sum();
        let total_3p_time: f64 = domains.values().map(|d| d.total_time).sum();
        let domain_count = domains.len();

        metrics.push(make_metric("3P Request Count", total_3p_requests as f64, "count"));
        metrics.push(make_metric("3P Total Size", total_3p_size, "bytes"));
        metrics.push(make_metric("3P Blocking Time", total_3p_time, "ms"));

        metrics.push(MetricResult {
            name: "3P Domains".to_string(),
            value: MetricValue::Number(domain_count as f64),
            unit: "count".to_string(),
            score: if domain_count > 10 { Score::Poor } else if domain_count > 5 { Score::NeedsWork } else { Score::Good },
            recommendation: if domain_count > 10 {
                Some("Too many third-party domains — each adds DNS/TLS overhead".to_string())
            } else { None },
        });

        if baseline_load_ms > 0.0 {
            metrics.push(MetricResult {
                name: "Page Load (with 3P)".to_string(),
                value: MetricValue::Number(baseline_load_ms),
                unit: "ms".to_string(),
                score: Score::Good,
                recommendation: None,
            });

            // Estimated 3P impact as percentage
            if total_3p_time > 0.0 && baseline_load_ms > 0.0 {
                let impact_pct = (total_3p_time / baseline_load_ms * 100.0).min(100.0);
                metrics.push(MetricResult {
                    name: "3P Time Impact".to_string(),
                    value: MetricValue::Text(format!("{:.0}% of load time", impact_pct)),
                    unit: String::new(),
                    score: if impact_pct > 50.0 { Score::Poor } else if impact_pct > 25.0 { Score::NeedsWork } else { Score::Good },
                    recommendation: if impact_pct > 30.0 {
                        Some("Third-party scripts contribute significantly to load time — consider lazy-loading or self-hosting".to_string())
                    } else { None },
                });
            }
        }

        // Top 5 third-party domains by impact
        let mut sorted_domains: Vec<&ThirdPartyDomain> = domains.values().collect();
        sorted_domains.sort_by(|a, b| b.total_size.partial_cmp(&a.total_size).unwrap());

        for (i, domain) in sorted_domains.iter().take(5).enumerate() {
            let types = domain.resource_types.join(",");
            metrics.push(MetricResult {
                name: format!("3P #{} {}", i + 1, domain.domain),
                value: MetricValue::Text(format!(
                    "{} reqs, {}, {:.0}ms [{}]",
                    domain.request_count,
                    crate::utils::format::format_bytes(domain.total_size),
                    domain.total_time,
                    types
                )),
                unit: String::new(),
                score: if domain.total_size > 200_000.0 || domain.total_time > 500.0 { Score::NeedsWork } else { Score::Good },
                recommendation: if domain.total_size > 200_000.0 {
                    Some(format!("{} transfers {} — consider self-hosting or lazy-loading",
                        domain.domain, crate::utils::format::format_bytes(domain.total_size)))
                } else { None },
            });
        }

        // Categorize third parties
        let analytics_domains = count_category(&domains, &["google-analytics", "googletagmanager", "analytics", "segment", "mixpanel", "hotjar", "clarity"]);
        let ad_domains = count_category(&domains, &["doubleclick", "googlesyndication", "adservice", "facebook.com/tr", "ads"]);
        let social_domains = count_category(&domains, &["facebook", "twitter", "linkedin", "instagram"]);

        if analytics_domains > 0 || ad_domains > 0 || social_domains > 0 {
            metrics.push(MetricResult {
                name: "3P Categories".to_string(),
                value: MetricValue::Text(format!(
                    "Analytics: {}, Ads: {}, Social: {}",
                    analytics_domains, ad_domains, social_domains
                )),
                unit: String::new(),
                score: Score::Good,
                recommendation: None,
            });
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

fn extract_domain(host: &str) -> String {
    let parts: Vec<&str> = host.split('.').collect();
    if parts.len() >= 2 {
        parts[parts.len()-2..].join(".")
    } else {
        host.to_string()
    }
}

fn count_category(domains: &HashMap<String, ThirdPartyDomain>, keywords: &[&str]) -> usize {
    domains.keys()
        .filter(|d| keywords.iter().any(|k| d.contains(k)))
        .count()
}
