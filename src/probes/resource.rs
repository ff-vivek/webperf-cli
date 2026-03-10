use crate::probes::Probe;
use crate::types::{MetricResult, MetricValue, ProbeResult, Score};
use crate::utils::metrics::make_metric;
use anyhow::Result;
use async_trait::async_trait;
use scraper::{Html, Selector};
use std::time::Instant;
use url::Url;

pub struct ResourceProbe;

struct ParsedData {
    js_urls: Vec<String>,
    css_urls: Vec<String>,
    third_party_scripts: u32,
    inline_script_count: usize,
    img_count: u32,
    lazy_loaded: u32,
    modern_format: u32,
    has_srcset: u32,
    font_preload_count: usize,
    preload_count: usize,
    prefetch_count: usize,
    dom_size: usize,
}

fn parse_html(url: &str, html_text: &str, page_host: &str) -> ParsedData {
    let document = Html::parse_document(html_text);

    let script_sel = Selector::parse("script[src]").unwrap();
    let inline_script_sel = Selector::parse("script:not([src])").unwrap();
    let css_sel = Selector::parse("link[rel='stylesheet']").unwrap();
    let img_sel = Selector::parse("img").unwrap();
    let font_preload_sel = Selector::parse("link[rel='preload'][as='font']").unwrap();
    let preload_sel = Selector::parse("link[rel='preload']").unwrap();
    let prefetch_sel = Selector::parse("link[rel='prefetch']").unwrap();
    let all_sel = Selector::parse("*").unwrap();

    let mut js_urls = Vec::new();
    let mut third_party_scripts = 0u32;

    for el in document.select(&script_sel) {
        if let Some(src) = el.value().attr("src") {
            let abs_url = make_absolute(url, src);
            if let Ok(u) = Url::parse(&abs_url) {
                let script_host = u.host_str().unwrap_or("").to_string();
                if script_host != page_host && !script_host.is_empty() {
                    third_party_scripts += 1;
                }
            }
            js_urls.push(abs_url);
        }
    }

    let inline_script_count = document.select(&inline_script_sel).count();

    let mut css_urls = Vec::new();
    for el in document.select(&css_sel) {
        if let Some(href) = el.value().attr("href") {
            css_urls.push(make_absolute(url, href));
        }
    }

    let mut img_count = 0u32;
    let mut lazy_loaded = 0u32;
    let mut modern_format = 0u32;
    let mut has_srcset = 0u32;

    for el in document.select(&img_sel) {
        img_count += 1;
        let attrs = el.value();
        if attrs.attr("loading") == Some("lazy") {
            lazy_loaded += 1;
        }
        if let Some(src) = attrs.attr("src") {
            if src.contains(".webp") || src.contains(".avif") {
                modern_format += 1;
            }
        }
        if attrs.attr("srcset").is_some() {
            has_srcset += 1;
        }
    }

    let font_preload_count = document.select(&font_preload_sel).count();
    let preload_count = document.select(&preload_sel).count();
    let prefetch_count = document.select(&prefetch_sel).count();
    let dom_size = document.select(&all_sel).count();

    ParsedData {
        js_urls, css_urls, third_party_scripts, inline_script_count,
        img_count, lazy_loaded, modern_format, has_srcset,
        font_preload_count, preload_count, prefetch_count, dom_size,
    }
}

impl ResourceProbe {
    pub fn new() -> Self { Self }
}

#[async_trait]
impl Probe for ResourceProbe {
    fn name(&self) -> &str { "Resource Analysis" }
    fn category(&self) -> &str { "Resources" }

    async fn run(&self, url: &str) -> Result<ProbeResult> {
        let start = Instant::now();
        let parsed = Url::parse(url)?;
        let page_host = parsed.host_str().unwrap_or("").to_string();

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .build()?;

        let resp = client.get(url).send().await?;
        let html_text = resp.text().await?;
        let url_owned = url.to_string();
        let data = parse_html(&url_owned, &html_text, &page_host);

        let mut metrics = Vec::new();

        let js_total_size = fetch_total_size(&client, &data.js_urls, 20).await;
        metrics.push(make_metric("JS Bundle Size", js_total_size, "bytes"));
        metrics.push(MetricResult {
            name: "JS Files".to_string(),
            value: MetricValue::Number(data.js_urls.len() as f64),
            unit: "count".to_string(),
            score: Score::Good,
            recommendation: None,
        });
        metrics.push(MetricResult {
            name: "Inline Scripts".to_string(),
            value: MetricValue::Number(data.inline_script_count as f64),
            unit: "count".to_string(),
            score: if data.inline_script_count > 5 { Score::NeedsWork } else { Score::Good },
            recommendation: if data.inline_script_count > 5 {
                Some("Consider externalizing inline scripts for better caching".to_string())
            } else { None },
        });
        metrics.push(make_metric("Third-party Scripts", data.third_party_scripts as f64, "count"));

        let css_total_size = fetch_total_size(&client, &data.css_urls, 20).await;
        metrics.push(make_metric("CSS Size", css_total_size, "bytes"));
        metrics.push(MetricResult {
            name: "CSS Files".to_string(),
            value: MetricValue::Number(data.css_urls.len() as f64),
            unit: "count".to_string(),
            score: Score::Good,
            recommendation: None,
        });

        metrics.push(make_metric("Image Count", data.img_count as f64, "count"));
        metrics.push(MetricResult {
            name: "Lazy Loaded Images".to_string(),
            value: MetricValue::Text(format!("{}/{}", data.lazy_loaded, data.img_count)),
            unit: String::new(),
            score: if data.img_count > 5 && data.lazy_loaded < data.img_count / 2 { Score::NeedsWork } else { Score::Good },
            recommendation: if data.img_count > 5 && data.lazy_loaded < data.img_count / 2 {
                Some("Add loading=\"lazy\" to below-the-fold images".to_string())
            } else { None },
        });
        metrics.push(MetricResult {
            name: "Modern Image Formats".to_string(),
            value: MetricValue::Text(format!("{}/{}", data.modern_format, data.img_count)),
            unit: String::new(),
            score: if data.img_count > 0 && data.modern_format == 0 { Score::NeedsWork } else { Score::Good },
            recommendation: if data.img_count > 0 && data.modern_format == 0 {
                Some("Convert images to WebP or AVIF for 25-50% size reduction".to_string())
            } else { None },
        });
        metrics.push(MetricResult {
            name: "Responsive Images".to_string(),
            value: MetricValue::Text(format!("{}/{}", data.has_srcset, data.img_count)),
            unit: String::new(),
            score: if data.img_count > 3 && data.has_srcset == 0 { Score::NeedsWork } else { Score::Good },
            recommendation: if data.img_count > 3 && data.has_srcset == 0 {
                Some("Use srcset for responsive images to serve correct sizes".to_string())
            } else { None },
        });

        metrics.push(MetricResult {
            name: "Font Preloads".to_string(),
            value: MetricValue::Number(data.font_preload_count as f64),
            unit: "count".to_string(),
            score: Score::Good,
            recommendation: None,
        });
        metrics.push(MetricResult {
            name: "Resource Hints".to_string(),
            value: MetricValue::Text(format!("{} preload, {} prefetch", data.preload_count, data.prefetch_count)),
            unit: String::new(),
            score: if data.preload_count == 0 { Score::NeedsWork } else { Score::Good },
            recommendation: if data.preload_count == 0 {
                Some("Add <link rel=\"preload\"> for critical resources (hero image, key font)".to_string())
            } else { None },
        });

        metrics.push(make_metric("DOM Size", data.dom_size as f64, "nodes"));

        let total_requests = data.js_urls.len() + data.css_urls.len() + data.img_count as usize + data.font_preload_count;
        metrics.push(make_metric("HTTP Requests", total_requests as f64, "count"));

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

fn make_absolute(base: &str, relative: &str) -> String {
    if relative.starts_with("http://") || relative.starts_with("https://") {
        return relative.to_string();
    }
    if relative.starts_with("//") {
        return format!("https:{}", relative);
    }
    if let Ok(base_url) = Url::parse(base) {
        if let Ok(abs) = base_url.join(relative) {
            return abs.to_string();
        }
    }
    relative.to_string()
}

async fn fetch_total_size(client: &reqwest::Client, urls: &[String], limit: usize) -> f64 {
    let mut total = 0f64;
    for url in urls.iter().take(limit) {
        if let Ok(resp) = client.head(url).send().await {
            if let Some(len) = resp.content_length() {
                total += len as f64;
            }
        }
    }
    total
}
