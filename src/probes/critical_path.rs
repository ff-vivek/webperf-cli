use crate::probes::Probe;
use crate::types::{MetricResult, MetricValue, ProbeResult, Score};
use crate::utils::metrics::make_metric;
use anyhow::Result;
use async_trait::async_trait;
use scraper::{Html, Selector};
use std::time::Instant;
use url::Url;

pub struct CriticalPathProbe;

impl CriticalPathProbe {
    pub fn new() -> Self { Self }
}

/// Synchronously extracted critical path data from HTML (Html is not Send)
struct CriticalPathData {
    render_blocking_scripts: Vec<BlockingResource>,
    render_blocking_css: Vec<BlockingResource>,
    head_script_count: usize,
    has_inline_critical_css: bool,
    deferred_scripts: usize,
    async_scripts: usize,
    total_head_resources: usize,
    has_dns_prefetch: bool,
    has_preconnect: bool,
    module_scripts: usize,
}

struct BlockingResource {
    url: String,
    size: Option<f64>,
}

fn extract_critical_path(url: &str, html: &str) -> CriticalPathData {
    let document = Html::parse_document(html);

    // Find the <head> section to identify render-blocking resources
    let head_sel = Selector::parse("head").unwrap();
    let script_sel = Selector::parse("head script").unwrap();
    let css_sel = Selector::parse("head link[rel='stylesheet']").unwrap();
    let style_sel = Selector::parse("head style").unwrap();
    let dns_prefetch_sel = Selector::parse("link[rel='dns-prefetch']").unwrap();
    let preconnect_sel = Selector::parse("link[rel='preconnect']").unwrap();

    let mut render_blocking_scripts = Vec::new();
    let mut render_blocking_css = Vec::new();
    let mut head_script_count = 0;
    let mut deferred_scripts = 0;
    let mut async_scripts = 0;
    let mut module_scripts = 0;

    // Analyze scripts in <head>
    for el in document.select(&script_sel) {
        let attrs = el.value();
        let has_defer = attrs.attr("defer").is_some();
        let has_async = attrs.attr("async").is_some();
        let is_module = attrs.attr("type") == Some("module");
        let src = attrs.attr("src");

        head_script_count += 1;

        if is_module { module_scripts += 1; }
        if has_defer { deferred_scripts += 1; }
        if has_async { async_scripts += 1; }

        // A script is render-blocking if it's in <head>, has a src, and no defer/async/module
        if src.is_some() && !has_defer && !has_async && !is_module {
            render_blocking_scripts.push(BlockingResource {
                url: make_absolute(url, src.unwrap()),
                size: None,
            });
        }
    }

    // Analyze CSS in <head>
    for el in document.select(&css_sel) {
        let attrs = el.value();
        let media = attrs.attr("media").unwrap_or("all");
        let href = attrs.attr("href");

        // CSS is render-blocking unless media is print or a non-matching query
        let is_blocking = media == "all" || media == "screen" || media.is_empty();

        if is_blocking {
            if let Some(href) = href {
                render_blocking_css.push(BlockingResource {
                    url: make_absolute(url, href),
                    size: None,
                });
            }
        }
    }

    // Check for inline critical CSS
    let has_inline_critical_css = document.select(&style_sel).next().is_some();

    let total_head_resources = document.select(&head_sel)
        .next()
        .map(|head| {
            let inner = head.inner_html();
            // Count script and link tags roughly
            inner.matches("<script").count() + inner.matches("<link").count()
        })
        .unwrap_or(0);

    let has_dns_prefetch = document.select(&dns_prefetch_sel).next().is_some();
    let has_preconnect = document.select(&preconnect_sel).next().is_some();

    CriticalPathData {
        render_blocking_scripts,
        render_blocking_css,
        head_script_count,
        has_inline_critical_css,
        deferred_scripts,
        async_scripts,
        total_head_resources,
        has_dns_prefetch,
        has_preconnect,
        module_scripts,
    }
}

#[async_trait]
impl Probe for CriticalPathProbe {
    fn name(&self) -> &str { "Critical Rendering Path" }
    fn category(&self) -> &str { "Critical Rendering Path" }

    async fn run(&self, url: &str) -> Result<ProbeResult> {
        let start = Instant::now();

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .build()?;

        let resp = client.get(url).send().await?;
        let html = resp.text().await?;
        let url_owned = url.to_string();
        let mut data = extract_critical_path(&url_owned, &html);

        // Fetch sizes of render-blocking resources
        for res in &mut data.render_blocking_scripts {
            if let Ok(resp) = client.head(&res.url).send().await {
                res.size = resp.content_length().map(|l| l as f64);
            }
        }
        for res in &mut data.render_blocking_css {
            if let Ok(resp) = client.head(&res.url).send().await {
                res.size = resp.content_length().map(|l| l as f64);
            }
        }

        let mut metrics = Vec::new();

        // Render-blocking scripts
        let blocking_script_count = data.render_blocking_scripts.len() as f64;
        let mut m = make_metric("Render-Blocking Scripts", blocking_script_count, "count");
        if blocking_script_count > 1.0 {
            m.recommendation = Some(format!(
                "Move {} render-blocking scripts to use defer/async or place before </body>",
                blocking_script_count as u32
            ));
        }
        metrics.push(m);

        // Render-blocking CSS
        let blocking_css_count = data.render_blocking_css.len() as f64;
        let mut m = make_metric("Render-Blocking CSS", blocking_css_count, "count");
        if blocking_css_count > 2.0 {
            m.recommendation = Some("Inline critical CSS and defer non-critical stylesheets with media queries".to_string());
        }
        metrics.push(m);

        // Critical path depth (blocking scripts + blocking CSS = serialized chain)
        let critical_depth = blocking_script_count + blocking_css_count;
        let mut m = make_metric("Critical Path Depth", critical_depth, "resources");
        if critical_depth > 4.0 {
            m.recommendation = Some("Reduce critical path depth by deferring non-essential resources".to_string());
        }
        metrics.push(m);

        // Total size of render-blocking resources
        let blocking_script_size: f64 = data.render_blocking_scripts.iter()
            .filter_map(|r| r.size).sum();
        let blocking_css_size: f64 = data.render_blocking_css.iter()
            .filter_map(|r| r.size).sum();
        let total_blocking_size = blocking_script_size + blocking_css_size;

        metrics.push(make_metric("Critical CSS Size", blocking_css_size, "bytes"));
        metrics.push(MetricResult {
            name: "Critical Path Size".to_string(),
            value: MetricValue::Number(total_blocking_size),
            unit: "bytes".to_string(),
            score: if total_blocking_size < 100_000.0 { Score::Good }
                   else if total_blocking_size < 300_000.0 { Score::NeedsWork }
                   else { Score::Poor },
            recommendation: if total_blocking_size > 200_000.0 {
                Some("Total render-blocking resources exceed 200KB — inline critical CSS and defer JS".to_string())
            } else { None },
        });

        // Head scripts analysis
        metrics.push(make_metric("Head Scripts", data.head_script_count as f64, "count"));

        metrics.push(MetricResult {
            name: "Deferred Scripts".to_string(),
            value: MetricValue::Text(format!("{}/{}", data.deferred_scripts, data.head_script_count)),
            unit: String::new(),
            score: if data.head_script_count > 0 && data.deferred_scripts == 0 { Score::NeedsWork } else { Score::Good },
            recommendation: if data.head_script_count > 2 && data.deferred_scripts == 0 {
                Some("Add defer attribute to head scripts that don't need synchronous execution".to_string())
            } else { None },
        });

        metrics.push(MetricResult {
            name: "Async Scripts".to_string(),
            value: MetricValue::Number(data.async_scripts as f64),
            unit: "count".to_string(),
            score: Score::Good,
            recommendation: None,
        });

        metrics.push(MetricResult {
            name: "Module Scripts".to_string(),
            value: MetricValue::Number(data.module_scripts as f64),
            unit: "count".to_string(),
            score: Score::Good,
            recommendation: None,
        });

        // Inline critical CSS
        metrics.push(MetricResult {
            name: "Inline Critical CSS".to_string(),
            value: MetricValue::Bool(data.has_inline_critical_css),
            unit: String::new(),
            score: if data.has_inline_critical_css { Score::Good } else { Score::NeedsWork },
            recommendation: if !data.has_inline_critical_css && blocking_css_count > 0.0 {
                Some("Inline critical above-the-fold CSS in a <style> tag to avoid render-blocking".to_string())
            } else { None },
        });

        // Connection hints
        metrics.push(MetricResult {
            name: "DNS Prefetch".to_string(),
            value: MetricValue::Bool(data.has_dns_prefetch),
            unit: String::new(),
            score: if data.has_dns_prefetch { Score::Good } else { Score::NeedsWork },
            recommendation: if !data.has_dns_prefetch {
                Some("Add <link rel=\"dns-prefetch\"> for third-party domains to reduce DNS latency".to_string())
            } else { None },
        });

        metrics.push(MetricResult {
            name: "Preconnect".to_string(),
            value: MetricValue::Bool(data.has_preconnect),
            unit: String::new(),
            score: if data.has_preconnect { Score::Good } else { Score::NeedsWork },
            recommendation: if !data.has_preconnect {
                Some("Add <link rel=\"preconnect\"> for critical third-party origins".to_string())
            } else { None },
        });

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
