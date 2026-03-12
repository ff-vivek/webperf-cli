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
    images_missing_dimensions: u32,
    font_preload_count: usize,
    preload_count: usize,
    prefetch_count: usize,
    dom_size: usize,
    font_display_found: bool,
    font_display_good: bool,
    font_face_count: usize,
    font_face_without_good_display: usize,
    external_font_origins: Vec<String>,
    font_preconnect_origins: Vec<String>,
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
    let mut images_missing_dimensions = 0u32;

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
        if attrs.attr("width").is_none() || attrs.attr("height").is_none() {
            images_missing_dimensions += 1;
        }
    }

    let font_preload_count = document.select(&font_preload_sel).count();
    let preload_count = document.select(&preload_sel).count();
    let prefetch_count = document.select(&prefetch_sel).count();
    let dom_size = document.select(&all_sel).count();

    // --- Font performance analysis ---
    let style_sel = Selector::parse("style").unwrap();
    let link_stylesheet_sel = Selector::parse("link[rel='stylesheet']").unwrap();
    let preconnect_sel = Selector::parse("link[rel='preconnect']").unwrap();

    let good_display_values = ["swap", "optional", "fallback"];

    // Collect all inline CSS text from <style> tags
    let mut all_inline_css = String::new();
    for el in document.select(&style_sel) {
        all_inline_css.push_str(&el.inner_html());
    }

    // Count @font-face rules and check font-display within them
    let font_face_count = all_inline_css.matches("@font-face").count();
    let mut font_face_with_good_display: usize = 0;
    let mut font_display_found = false;

    // Split on @font-face and skip the first segment (text before first @font-face)
    let segments: Vec<&str> = all_inline_css.split("@font-face").collect();
    for block in segments.iter().skip(1) {
        if let Some(fd_pos) = block.find("font-display") {
            font_display_found = true;
            // Extract the value after font-display: ...;
            let after = &block[fd_pos..];
            if let Some(colon_pos) = after.find(':') {
                let value_part = &after[colon_pos + 1..];
                let value = value_part.split(';').next().unwrap_or("").trim().to_lowercase();
                if good_display_values.iter().any(|v| value == *v) {
                    font_face_with_good_display += 1;
                }
            }
        }
    }

    // Also check for font-display in inline style attributes or <style> tags (outside @font-face)
    if !font_display_found && all_inline_css.contains("font-display") {
        font_display_found = true;
    }

    // Check font-display in <link> stylesheet hrefs (Google Fonts URLs contain &display=swap)
    let mut google_fonts_good_display: usize = 0;
    for el in document.select(&link_stylesheet_sel) {
        if let Some(href) = el.value().attr("href") {
            let href_lower = href.to_lowercase();
            if href_lower.contains("display=swap")
                || href_lower.contains("display=optional")
                || href_lower.contains("display=fallback")
            {
                font_display_found = true;
                google_fonts_good_display += 1;
            }
        }
    }

    let _total_good_display = font_face_with_good_display + google_fonts_good_display;
    let font_face_without_good_display = font_face_count.saturating_sub(font_face_with_good_display);
    let font_display_good = font_display_found
        && (font_face_count == 0 || font_face_without_good_display == 0);

    // Detect external font origins from <link> tags
    let font_cdn_domains = [
        "fonts.googleapis.com",
        "fonts.gstatic.com",
        "use.typekit.net",
        "fast.fonts.net",
        "cloud.typography.com",
        "use.fontawesome.com",
        "kit.fontawesome.com",
    ];
    let mut external_font_origins: Vec<String> = Vec::new();
    for el in document.select(&link_stylesheet_sel) {
        if let Some(href) = el.value().attr("href") {
            if let Ok(u) = Url::parse(&make_absolute(url, href)) {
                let host = u.host_str().unwrap_or("").to_lowercase();
                if font_cdn_domains.iter().any(|d| host == *d) {
                    let origin = format!("{}://{}", u.scheme(), host);
                    if !external_font_origins.contains(&origin) {
                        external_font_origins.push(origin);
                    }
                }
            }
        }
    }
    // Also check font preload links for external origins
    for el in document.select(&font_preload_sel) {
        if let Some(href) = el.value().attr("href") {
            if let Ok(u) = Url::parse(&make_absolute(url, href)) {
                let host = u.host_str().unwrap_or("").to_lowercase();
                if host != page_host && !host.is_empty() {
                    let origin = format!("{}://{}", u.scheme(), host);
                    if !external_font_origins.contains(&origin) {
                        external_font_origins.push(origin);
                    }
                }
            }
        }
    }

    // Collect preconnect origins
    let mut font_preconnect_origins: Vec<String> = Vec::new();
    for el in document.select(&preconnect_sel) {
        if let Some(href) = el.value().attr("href") {
            let href_lower = href.to_lowercase();
            if font_cdn_domains.iter().any(|d| href_lower.contains(d)) {
                if !font_preconnect_origins.contains(&href_lower) {
                    font_preconnect_origins.push(href_lower);
                }
            }
        }
    }

    ParsedData {
        js_urls, css_urls, third_party_scripts, inline_script_count,
        img_count, lazy_loaded, modern_format, has_srcset,
        images_missing_dimensions,
        font_preload_count, preload_count, prefetch_count, dom_size,
        font_display_found, font_display_good,
        font_face_count, font_face_without_good_display,
        external_font_origins, font_preconnect_origins,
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
        let missing_dims = data.images_missing_dimensions;
        metrics.push(MetricResult {
            name: "Images Missing Dimensions".to_string(),
            value: MetricValue::Number(missing_dims as f64),
            unit: "count".to_string(),
            score: if missing_dims == 0 { Score::Good } else if missing_dims <= 2 { Score::NeedsWork } else { Score::Poor },
            recommendation: if missing_dims > 0 {
                Some("Add width and height attributes to all <img> tags to prevent layout shifts".to_string())
            } else { None },
        });

        metrics.push(MetricResult {
            name: "Font Preloads".to_string(),
            value: MetricValue::Number(data.font_preload_count as f64),
            unit: "count".to_string(),
            score: Score::Good,
            recommendation: None,
        });

        // Font Display Strategy
        let has_custom_fonts = data.font_face_count > 0
            || data.font_preload_count > 0
            || !data.external_font_origins.is_empty();
        let font_display_score = if !has_custom_fonts {
            Score::Good
        } else if data.font_display_good {
            Score::Good
        } else {
            Score::NeedsWork
        };
        metrics.push(MetricResult {
            name: "Font Display Strategy".to_string(),
            value: MetricValue::Bool(data.font_display_found),
            unit: String::new(),
            score: font_display_score.clone(),
            recommendation: if font_display_score != Score::Good {
                Some("Add font-display: swap (or optional) to @font-face rules to prevent invisible text (FOIT)".to_string())
            } else { None },
        });

        // FOIT Risk
        let foit_score = if !has_custom_fonts {
            Score::Good
        } else if data.font_face_without_good_display == 0 && data.font_display_good {
            Score::Good
        } else if data.font_face_without_good_display > 1 {
            Score::Poor
        } else {
            Score::NeedsWork
        };
        let foit_label = match &foit_score {
            Score::Good => "Low",
            Score::NeedsWork => "Medium",
            Score::Poor => "High",
        };
        metrics.push(MetricResult {
            name: "FOIT Risk".to_string(),
            value: MetricValue::Text(foit_label.to_string()),
            unit: String::new(),
            score: foit_score.clone(),
            recommendation: match foit_score {
                Score::Good => None,
                Score::NeedsWork => Some("Fonts detected without font-display strategy — add font-display: swap or optional to @font-face rules".to_string()),
                Score::Poor => Some("Multiple fonts without font-display — high risk of Flash of Invisible Text (FOIT). Add font-display: swap or optional to all @font-face rules".to_string()),
            },
        });

        // Font Preconnect
        let missing_preconnects: Vec<&String> = data.external_font_origins.iter()
            .filter(|origin| {
                !data.font_preconnect_origins.iter().any(|pc| pc.contains(origin.as_str()))
            })
            .collect();
        let font_preconnect_score = if data.external_font_origins.is_empty() {
            Score::Good
        } else if missing_preconnects.is_empty() {
            Score::Good
        } else {
            Score::NeedsWork
        };
        metrics.push(MetricResult {
            name: "Font Preconnect".to_string(),
            value: MetricValue::Text(
                if data.external_font_origins.is_empty() {
                    "No external fonts".to_string()
                } else {
                    format!("{}/{} origins preconnected",
                        data.external_font_origins.len() - missing_preconnects.len(),
                        data.external_font_origins.len())
                }
            ),
            unit: String::new(),
            score: font_preconnect_score.clone(),
            recommendation: if font_preconnect_score != Score::Good {
                Some(format!(
                    "Add <link rel=\"preconnect\"> for font origins: {}",
                    missing_preconnects.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
                ))
            } else { None },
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
