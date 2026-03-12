use crate::orchestrator::Orchestrator;
use crate::probes;
use crate::renderer::{calculate_overall_score, collect_recommendations, Renderer};
use crate::types::{AnalysisResult, CrawlResult, CrawlSummary};
use colored::*;
use scraper::{Html, Selector};
use std::collections::{HashMap, HashSet};
use url::Url;

/// Options forwarded from CLI to each crawled page analysis
#[derive(Clone)]
pub struct CrawlOptions {
    pub force_flutter: bool,
    pub no_flutter: bool,
    pub lighthouse: bool,
    pub wcag_level: Option<crate::probes::wcag::WcagLevel>,
}

pub struct Crawler {
    max_depth: u32,
    max_pages: usize,
    timeout: u64,
    json_mode: bool,
    options: CrawlOptions,
}

impl Crawler {
    pub fn new(max_depth: u32, max_pages: usize, timeout: u64, json_mode: bool, options: CrawlOptions) -> Self {
        Self { max_depth, max_pages, timeout, json_mode, options }
    }

    pub async fn crawl(&self, start_url: &str) -> CrawlResult {
        let base = Url::parse(start_url).unwrap();
        let base_host = base.host_str().unwrap_or("").to_string();

        let mut visited: HashSet<String> = HashSet::new();
        let mut queue: Vec<(String, u32)> = vec![(start_url.to_string(), 0)];
        let mut results: Vec<AnalysisResult> = Vec::new();

        if !self.json_mode {
            println!(
                "\n  {} Crawling {} (depth: {}, max: {} pages)",
                "🕷".white(),
                start_url.cyan(),
                self.max_depth,
                self.max_pages
            );
        }

        while let Some((url, depth)) = queue.pop() {
            if visited.contains(&url) || visited.len() >= self.max_pages {
                continue;
            }
            visited.insert(url.clone());

            if !self.json_mode {
                println!(
                    "\n  {} [{}/{}] {} (depth {})",
                    "▸".cyan(),
                    visited.len(),
                    self.max_pages,
                    url.white(),
                    depth
                );
                println!("{}", "─".repeat(70).dimmed());
            }

            // Run analysis on this page with all forwarded options
            let mut orchestrator = Orchestrator::new(url.clone(), self.timeout);

            // Add WCAG probe if requested
            if let Some(level) = self.options.wcag_level {
                orchestrator.add_probe(Box::new(probes::wcag::WcagProbe::new(level)));
            }

            // Add Flutter probe (auto-detect or forced)
            if !self.options.no_flutter {
                let is_flutter = if self.options.force_flutter {
                    true
                } else {
                    probes::flutter::detect_flutter(&url).await
                };
                if is_flutter {
                    if !self.json_mode {
                        println!("  {} Flutter Web detected", "✓".green());
                    }
                    orchestrator.add_probe(Box::new(probes::flutter::FlutterProbe::new()));
                }
            }

            // Add Lighthouse if requested
            if self.options.lighthouse {
                orchestrator.add_probe(Box::new(probes::lighthouse::LighthouseProbe::new()));
            }

            let probe_results = orchestrator.run(self.json_mode).await;

            let (score, grade) = calculate_overall_score(&probe_results);
            let recommendations = collect_recommendations(&probe_results);

            let analysis = AnalysisResult {
                url: url.clone(),
                timestamp: chrono::Utc::now().to_rfc3339(),
                probes: probe_results,
                overall_score: score,
                grade,
                recommendations,
                ai_recommendations: None,
                waterfall: None,
                screenshots: None,
            };

            if !self.json_mode {
                Renderer::print_summary(&analysis);
            }

            results.push(analysis);

            // Discover links if we haven't reached max depth
            if depth < self.max_depth && visited.len() < self.max_pages {
                if let Ok(links) = discover_links(&url, &base_host).await {
                    for link in links {
                        if !visited.contains(&link) {
                            queue.push((link, depth + 1));
                        }
                    }
                }
            }
        }

        // Build summary
        let summary = build_summary(&results);
        CrawlResult { pages: results, summary }
    }
}

async fn discover_links(url: &str, base_host: &str) -> anyhow::Result<Vec<String>> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()?;

    let resp = client.get(url).send().await?;
    let html = resp.text().await?;

    // Parse synchronously (Html is not Send)
    let links = extract_links(url, &html, base_host);
    Ok(links)
}

fn extract_links(base_url: &str, html: &str, base_host: &str) -> Vec<String> {
    let document = Html::parse_document(html);
    let a_sel = Selector::parse("a[href]").unwrap();
    let mut links = Vec::new();
    let mut seen = HashSet::new();

    for el in document.select(&a_sel) {
        if let Some(href) = el.value().attr("href") {
            // Skip anchors, javascript:, mailto:, etc.
            if href.starts_with('#') || href.starts_with("javascript:") || href.starts_with("mailto:") {
                continue;
            }

            let abs = make_absolute(base_url, href);
            if let Ok(parsed) = Url::parse(&abs) {
                let host = parsed.host_str().unwrap_or("").to_string();
                // Only follow same-domain links
                if host == base_host {
                    let clean = format!("{}://{}{}", parsed.scheme(), host, parsed.path());
                    if !seen.contains(&clean) {
                        seen.insert(clean.clone());
                        links.push(clean);
                    }
                }
            }
        }
    }

    links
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

fn build_summary(results: &[AnalysisResult]) -> CrawlSummary {
    if results.is_empty() {
        return CrawlSummary {
            total_pages: 0,
            avg_score: 0.0,
            avg_grade: "F".to_string(),
            common_issues: Vec::new(),
            worst_page: None,
            best_page: None,
        };
    }

    let total_pages = results.len();
    let avg_score = results.iter().map(|r| r.overall_score).sum::<f64>() / total_pages as f64;
    let avg_grade = if avg_score >= 90.0 { "A" }
        else if avg_score >= 80.0 { "B" }
        else if avg_score >= 70.0 { "C" }
        else if avg_score >= 50.0 { "D" }
        else { "F" };

    let worst_page = results.iter()
        .min_by(|a, b| a.overall_score.partial_cmp(&b.overall_score).unwrap())
        .map(|r| format!("{} ({:.0})", r.url, r.overall_score));

    let best_page = results.iter()
        .max_by(|a, b| a.overall_score.partial_cmp(&b.overall_score).unwrap())
        .map(|r| format!("{} ({:.0})", r.url, r.overall_score));

    // Find common issues (recommendations appearing on >50% of pages)
    let mut issue_counts: HashMap<String, usize> = HashMap::new();
    for result in results {
        let mut seen_issues: HashSet<String> = HashSet::new();
        for rec in &result.recommendations {
            if seen_issues.insert(rec.message.clone()) {
                *issue_counts.entry(rec.message.clone()).or_insert(0) += 1;
            }
        }
    }
    let threshold = (total_pages as f64 * 0.5).ceil() as usize;
    let mut common_issues: Vec<String> = issue_counts.into_iter()
        .filter(|(_, count)| *count >= threshold)
        .map(|(msg, count)| format!("{} ({}/{} pages)", msg, count, total_pages))
        .collect();
    common_issues.sort();

    CrawlSummary {
        total_pages,
        avg_score,
        avg_grade: avg_grade.to_string(),
        common_issues,
        worst_page,
        best_page,
    }
}
