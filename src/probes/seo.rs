use crate::probes::Probe;
use crate::types::{ProbeResult, Score};
use crate::utils::metrics::{make_bool_metric, make_metric_with_rec, make_text_metric};
use anyhow::Result;
use async_trait::async_trait;
use scraper::{Html, Selector};
use std::time::Instant;
use url::Url;

pub struct SeoProbe;

impl SeoProbe {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl Probe for SeoProbe {
    fn name(&self) -> &str {
        "SEO"
    }

    fn category(&self) -> &str {
        "SEO & Discoverability"
    }

    fn timeout_secs(&self) -> u64 {
        30
    }

    async fn run(&self, url: &str) -> Result<ProbeResult> {
        let start = Instant::now();
        let client = reqwest::Client::builder()
            .danger_accept_invalid_certs(true)
            .timeout(std::time::Duration::from_secs(15))
            .build()?;

        let mut metrics = Vec::new();

        // Fetch the main page
        let resp = client.get(url).send().await?;
        let html_text = resp.text().await?;

        // All HTML parsing in a block so `document` (non-Send) is dropped before async calls
        let (mut metrics, parsed_url) = {
        let document = Html::parse_document(&html_text);

        // ── 1. Meta Tags ──────────────────────────────────────────────

        // Title
        let title_sel = Selector::parse("title").unwrap();
        let title = document
            .select(&title_sel)
            .next()
            .map(|el| el.text().collect::<String>().trim().to_string());

        match &title {
            None => {
                metrics.push(make_text_metric(
                    "Title Tag",
                    "Missing",
                    Score::Poor,
                    Some("Add a <title> tag — it is critical for search rankings and click-through rates"),
                ));
            }
            Some(t) if t.is_empty() => {
                metrics.push(make_text_metric(
                    "Title Tag",
                    "Empty",
                    Score::Poor,
                    Some("The <title> tag is empty — provide a descriptive title between 30-60 characters"),
                ));
            }
            Some(t) => {
                let len = t.len();
                let (score, rec) = if len < 30 {
                    (
                        Score::NeedsWork,
                        Some("Title is too short — aim for 30-60 characters for optimal display in search results"),
                    )
                } else if len > 60 {
                    (
                        Score::NeedsWork,
                        Some("Title exceeds 60 characters and may be truncated in search results"),
                    )
                } else {
                    (Score::Good, None)
                };
                metrics.push(make_text_metric(
                    "Title Tag",
                    &format!("{} ({} chars)", truncate(t, 50), len),
                    score,
                    rec,
                ));
            }
        }

        // Meta Description
        let meta_desc_sel = Selector::parse("meta[name='description']").unwrap();
        let meta_desc = document
            .select(&meta_desc_sel)
            .next()
            .and_then(|el| el.value().attr("content").map(|s| s.trim().to_string()));

        match &meta_desc {
            None => {
                metrics.push(make_text_metric(
                    "Meta Description",
                    "Missing",
                    Score::Poor,
                    Some("Add a meta description — it directly influences click-through rates from search results"),
                ));
            }
            Some(d) if d.is_empty() => {
                metrics.push(make_text_metric(
                    "Meta Description",
                    "Empty",
                    Score::Poor,
                    Some("The meta description is empty — write a compelling summary of 120-160 characters"),
                ));
            }
            Some(d) => {
                let len = d.len();
                let (score, rec) = if len < 120 {
                    (
                        Score::NeedsWork,
                        Some("Meta description is short — aim for 120-160 characters for best results"),
                    )
                } else if len > 160 {
                    (
                        Score::NeedsWork,
                        Some("Meta description exceeds 160 characters and may be truncated in search results"),
                    )
                } else {
                    (Score::Good, None)
                };
                metrics.push(make_text_metric(
                    "Meta Description",
                    &format!("{} ({} chars)", truncate(d, 60), len),
                    score,
                    rec,
                ));
            }
        }

        // Viewport Meta
        let viewport_sel = Selector::parse("meta[name='viewport']").unwrap();
        let has_viewport = document.select(&viewport_sel).next().is_some();
        metrics.push(make_bool_metric(
            "Viewport Meta",
            has_viewport,
            if has_viewport { Score::Good } else { Score::Poor },
            if has_viewport {
                None
            } else {
                Some("Add <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"> for mobile-friendly rendering")
            },
        ));

        // ── 2. Open Graph ─────────────────────────────────────────────

        let og_tags = ["og:title", "og:description", "og:image", "og:url"];
        let mut og_present = 0u32;
        let mut og_missing = Vec::new();

        for tag in &og_tags {
            let selector_str = format!("meta[property='{}']", tag);
            let sel = Selector::parse(&selector_str).unwrap();
            if document.select(&sel).next().is_some() {
                og_present += 1;
            } else {
                og_missing.push(*tag);
            }
        }

        let og_score = if og_present == 4 {
            Score::Good
        } else if og_present >= 2 {
            Score::NeedsWork
        } else {
            Score::Poor
        };
        let og_rec = if og_missing.is_empty() {
            None
        } else {
            Some(format!(
                "Add missing Open Graph tags: {} — they improve link previews on social media",
                og_missing.join(", ")
            ))
        };
        metrics.push(make_text_metric(
            "Open Graph Tags",
            &format!("{}/4 present", og_present),
            og_score,
            og_rec.as_deref(),
        ));

        // ── 3. Twitter Cards ──────────────────────────────────────────

        let twitter_tags = ["twitter:card", "twitter:title", "twitter:description"];
        let mut tw_present = 0u32;
        let mut tw_missing = Vec::new();

        for tag in &twitter_tags {
            let selector_str = format!("meta[name='{}']", tag);
            let sel = Selector::parse(&selector_str).unwrap();
            if document.select(&sel).next().is_some() {
                tw_present += 1;
            } else {
                tw_missing.push(*tag);
            }
        }

        let tw_score = if tw_present == 3 {
            Score::Good
        } else if tw_present >= 1 {
            Score::NeedsWork
        } else {
            Score::Poor
        };
        let tw_rec = if tw_missing.is_empty() {
            None
        } else {
            Some(format!(
                "Add missing Twitter Card tags: {} — they control how links appear on Twitter/X",
                tw_missing.join(", ")
            ))
        };
        metrics.push(make_text_metric(
            "Twitter Card Tags",
            &format!("{}/3 present", tw_present),
            tw_score,
            tw_rec.as_deref(),
        ));

        // ── 4. Structured Data ────────────────────────────────────────

        let jsonld_sel = Selector::parse("script[type='application/ld+json']").unwrap();
        let jsonld_count = document.select(&jsonld_sel).count();

        let microdata_sel = Selector::parse("[itemscope]").unwrap();
        let microdata_count = document.select(&microdata_sel).count();

        let has_structured = jsonld_count > 0 || microdata_count > 0;
        let structured_desc = match (jsonld_count, microdata_count) {
            (0, 0) => "None detected".to_string(),
            (j, 0) => format!("{} JSON-LD block(s)", j),
            (0, m) => format!("{} Microdata item(s)", m),
            (j, m) => format!("{} JSON-LD + {} Microdata", j, m),
        };

        metrics.push(make_text_metric(
            "Structured Data",
            &structured_desc,
            if has_structured { Score::Good } else { Score::NeedsWork },
            if has_structured {
                None
            } else {
                Some("Add structured data (JSON-LD recommended) to enable rich results in search engines")
            },
        ));

        // ── 5. Canonical URL ──────────────────────────────────────────

        let canonical_sel = Selector::parse("link[rel='canonical']").unwrap();
        let canonical = document
            .select(&canonical_sel)
            .next()
            .and_then(|el| el.value().attr("href").map(|s| s.to_string()));

        metrics.push(make_bool_metric(
            "Canonical URL",
            canonical.is_some(),
            if canonical.is_some() { Score::Good } else { Score::NeedsWork },
            if canonical.is_some() {
                None
            } else {
                Some("Add a <link rel=\"canonical\"> tag to prevent duplicate content issues")
            },
        ));

        // ── 6. Hreflang Tags ─────────────────────────────────────────

        let hreflang_sel = Selector::parse("link[rel='alternate'][hreflang]").unwrap();
        let hreflang_count = document.select(&hreflang_sel).count();

        metrics.push(make_text_metric(
            "Hreflang Tags",
            &if hreflang_count > 0 {
                format!("{} language variant(s)", hreflang_count)
            } else {
                "None".to_string()
            },
            Score::Good, // hreflang is optional; its absence is not penalized
            if hreflang_count == 0 {
                Some("If your site targets multiple languages/regions, add hreflang tags to help search engines serve the correct version")
            } else {
                None
            },
        ));

        // ── 7. Heading Hierarchy ──────────────────────────────────────

        let h1_sel = Selector::parse("h1").unwrap();
        let h1_count = document.select(&h1_sel).count();

        let (h1_score, h1_rec) = match h1_count {
            0 => (
                Score::Poor,
                Some("Add exactly one <h1> tag — it signals the main topic of the page to search engines"),
            ),
            1 => (Score::Good, None),
            _ => (
                Score::NeedsWork,
                Some("Multiple <h1> tags found — use exactly one <h1> for the primary heading"),
            ),
        };
        metrics.push(make_metric_with_rec(
            "H1 Tags",
            h1_count as f64,
            "count",
            h1_rec.unwrap_or(""),
        ));
        // Override the automatic score from thresholds with our explicit logic
        if let Some(last) = metrics.last_mut() {
            last.score = h1_score;
            if h1_rec.is_none() {
                last.recommendation = None;
            }
        }

        let mut has_subheadings = false;
        for level in 2..=6 {
            let sel_str = format!("h{}", level);
            let sel = Selector::parse(&sel_str).unwrap();
            if document.select(&sel).next().is_some() {
                has_subheadings = true;
                break;
            }
        }

        metrics.push(make_bool_metric(
            "Subheadings (H2-H6)",
            has_subheadings,
            if has_subheadings { Score::Good } else { Score::NeedsWork },
            if has_subheadings {
                None
            } else {
                Some("Add subheadings (H2-H6) to structure your content — they help both readers and search engines")
            },
        ));

        // ── 8. Image Alt Text ─────────────────────────────────────────

        let img_sel = Selector::parse("img").unwrap();
        let mut total_images = 0u32;
        let mut missing_alt = 0u32;

        for el in document.select(&img_sel) {
            total_images += 1;
            match el.value().attr("alt") {
                None => missing_alt += 1,
                Some(alt) if alt.trim().is_empty() => missing_alt += 1,
                _ => {}
            }
        }

        let alt_score = if total_images == 0 || missing_alt == 0 {
            Score::Good
        } else if (missing_alt as f64 / total_images as f64) < 0.25 {
            Score::NeedsWork
        } else {
            Score::Poor
        };
        let alt_desc = if total_images == 0 {
            "No images found".to_string()
        } else {
            format!("{} of {} images missing alt text", missing_alt, total_images)
        };
        metrics.push(make_text_metric(
            "Image Alt Text",
            &alt_desc,
            alt_score,
            if missing_alt > 0 {
                Some("Add descriptive alt attributes to all images — they improve accessibility and image search ranking")
            } else {
                None
            },
        ));

        // ── 9. Internal / External Links ──────────────────────────────

        let parsed_url = Url::parse(url).ok();
        let page_host = parsed_url
            .as_ref()
            .and_then(|u| u.host_str())
            .unwrap_or("")
            .to_string();

        let a_sel = Selector::parse("a[href]").unwrap();
        let mut internal_links = 0u32;
        let mut external_links = 0u32;

        for el in document.select(&a_sel) {
            if let Some(href) = el.value().attr("href") {
                let href = href.trim();
                if href.is_empty() || href.starts_with('#') || href.starts_with("javascript:") {
                    continue;
                }
                if href.starts_with('/') || href.starts_with('.') {
                    internal_links += 1;
                } else if let Ok(link_url) = Url::parse(href) {
                    let link_host = link_url.host_str().unwrap_or("");
                    if link_host == page_host || link_host.ends_with(&format!(".{}", page_host)) {
                        internal_links += 1;
                    } else {
                        external_links += 1;
                    }
                } else {
                    // Relative links that don't start with / or .
                    internal_links += 1;
                }
            }
        }

        let total_links = internal_links + external_links;
        let link_score = if internal_links >= 3 { Score::Good } else { Score::NeedsWork };
        metrics.push(make_text_metric(
            "Internal Links",
            &format!("{} internal, {} external ({} total)", internal_links, external_links, total_links),
            link_score,
            if internal_links < 3 {
                Some("Add more internal links to help search engines discover and understand your site structure")
            } else {
                None
            },
        ));

        // Return metrics and parsed_url from the block
        (metrics, parsed_url)
        }; // end HTML parsing block — `document` dropped here

        // ── 10. robots.txt ────────────────────────────────────────────

        let base_url = parsed_url
            .as_ref()
            .map(|u| format!("{}://{}", u.scheme(), u.host_str().unwrap_or("")))
            .unwrap_or_else(|| url.to_string());

        let robots_url = format!("{}/robots.txt", base_url);
        let robots_body = match client.get(&robots_url).send().await {
            Ok(resp) if resp.status().is_success() => {
                let body = resp.text().await.unwrap_or_default();
                if body.to_lowercase().contains("user-agent") {
                    Some(body)
                } else {
                    None
                }
            }
            _ => None,
        };

        let has_robots = robots_body.is_some();
        metrics.push(make_bool_metric(
            "robots.txt",
            has_robots,
            if has_robots { Score::Good } else { Score::NeedsWork },
            if has_robots {
                None
            } else {
                Some("Add a valid robots.txt file to guide search engine crawlers")
            },
        ));

        // ── 11. Sitemap ──────────────────────────────────────────────

        let mut has_sitemap = false;

        // Check robots.txt for sitemap reference
        if let Some(ref robots) = robots_body {
            if robots.to_lowercase().contains("sitemap:") {
                has_sitemap = true;
            }
        }

        // Fallback: check /sitemap.xml directly
        if !has_sitemap {
            let sitemap_url = format!("{}/sitemap.xml", base_url);
            if let Ok(resp) = client.get(&sitemap_url).send().await {
                if resp.status().is_success() {
                    let body = resp.text().await.unwrap_or_default();
                    if body.contains("<urlset") || body.contains("<sitemapindex") {
                        has_sitemap = true;
                    }
                }
            }
        }

        metrics.push(make_bool_metric(
            "Sitemap",
            has_sitemap,
            if has_sitemap { Score::Good } else { Score::NeedsWork },
            if has_sitemap {
                None
            } else {
                Some("Add a sitemap.xml and reference it in robots.txt to improve crawl efficiency")
            },
        ));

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

/// Truncate a string to `max_len` characters, appending "..." if truncated.
fn truncate(s: &str, max_len: usize) -> String {
    if s.len() <= max_len {
        s.to_string()
    } else {
        format!("{}...", &s[..max_len])
    }
}
