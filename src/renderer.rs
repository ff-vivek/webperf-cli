use crate::orchestrator::ProbeEvent;
use crate::types::{AnalysisResult, CrawlResult, MetricValue, ProbeResult, Recommendation, Score, WaterfallEntry};
use colored::*;
use comfy_table::{modifiers::UTF8_ROUND_CORNERS, presets::UTF8_FULL, Table, Cell, ContentArrangement, Color as TableColor};
use tokio::sync::mpsc;

pub struct Renderer {
    json_mode: bool,
}

impl Renderer {
    pub fn new(json_mode: bool) -> Self {
        Self { json_mode }
    }

    pub async fn listen(&self, mut rx: mpsc::Receiver<ProbeEvent>) {
        while let Some(event) = rx.recv().await {
            match event {
                ProbeEvent::Started(name) => {
                    if !self.json_mode {
                        println!("  {} {}", "◉".yellow(), name.white().bold());
                    }
                }
                ProbeEvent::WarmingUp(name) => {
                    if !self.json_mode {
                        println!("  {} {} {}", "🔄".to_string(), name.white(), "(warming cache…)".dimmed());
                    }
                }
                ProbeEvent::Completed(result) => {
                    if self.json_mode {
                        if let Ok(json) = serde_json::to_string(&result) {
                            println!("{}", json);
                        }
                    } else {
                        self.print_probe_result(&result);
                    }
                }
                ProbeEvent::Failed(name, error) => {
                    if self.json_mode {
                        println!(r#"{{"probe":"{}","error":"{}"}}"#, name, error);
                    } else {
                        println!("  {} {} — {}", "✗".red(), name.white().bold(), error.red());
                    }
                }
                ProbeEvent::AllDone => break,
            }
        }
    }

    fn print_probe_result(&self, result: &ProbeResult) {
        println!(
            "\n  {} {}  {}",
            "✓".green(),
            result.probe_name.white().bold(),
            format!("({}ms)", result.duration_ms).dimmed()
        );

        for metric in &result.metrics {
            // Skip internal data metrics
            if metric.name.starts_with("__") { continue; }

            let score_indicator = match metric.score {
                Score::Good => "●".green(),
                Score::NeedsWork => "●".yellow(),
                Score::Poor => "●".red(),
            };

            let value_str = match &metric.value {
                MetricValue::Number(n) => {
                    if metric.unit == "bytes" {
                        crate::utils::format::format_bytes(*n)
                    } else if metric.unit == "ms" {
                        crate::utils::format::format_duration(*n)
                    } else {
                        format!("{}", metric.value)
                    }
                }
                _ => format!("{}", metric.value),
            };

            let unit_str = match metric.unit.as_str() {
                "bytes" | "ms" | "json" => String::new(),
                "" => String::new(),
                u => format!(" {}", u),
            };

            println!(
                "    {} {:<28} {}{}",
                score_indicator,
                metric.name.dimmed(),
                value_str.white(),
                unit_str.dimmed()
            );
        }
    }

    pub fn print_summary(analysis: &AnalysisResult) {
        println!("\n{}", "═".repeat(70).dimmed());
        println!(
            "  {} {}",
            "RESULTS".white().bold(),
            analysis.url.dimmed()
        );
        println!("{}", "═".repeat(70).dimmed());

        let mut table = Table::new();
        table.load_preset(UTF8_FULL)
            .apply_modifier(UTF8_ROUND_CORNERS)
            .set_content_arrangement(ContentArrangement::Dynamic)
            .set_width(70);

        table.set_header(vec![
            Cell::new("Category").fg(TableColor::White),
            Cell::new("Score").fg(TableColor::White),
            Cell::new("Key Findings").fg(TableColor::White),
        ]);

        for probe in &analysis.probes {
            let probe_score = calculate_probe_score(probe);
            let weight = probe_weight(&probe.category);
            let score_color = if probe_score >= 75.0 {
                TableColor::Green
            } else if probe_score >= 50.0 {
                TableColor::Yellow
            } else {
                TableColor::Red
            };

            let key_findings: Vec<String> = probe.metrics.iter()
                .filter(|m| !m.name.starts_with("__"))
                .filter(|m| matches!(m.value, MetricValue::Number(_) | MetricValue::Bool(_)))
                .take(3)
                .map(|m| {
                    let val = match &m.value {
                        MetricValue::Number(n) => {
                            if m.unit == "bytes" {
                                crate::utils::format::format_bytes(*n)
                            } else if m.unit == "ms" {
                                crate::utils::format::format_duration(*n)
                            } else {
                                format!("{}", m.value)
                            }
                        }
                        _ => format!("{}", m.value),
                    };
                    format!("{}: {}", m.name, val)
                })
                .collect();

            let weight_str = if weight != 1.0 {
                format!("{:.0} (x{})", probe_score, weight)
            } else {
                format!("{:.0}", probe_score)
            };

            table.add_row(vec![
                Cell::new(&probe.category),
                Cell::new(weight_str).fg(score_color),
                Cell::new(key_findings.join(", ")),
            ]);
        }

        let grade_color = match analysis.grade.as_str() {
            "A" | "A+" => TableColor::Green,
            "B" | "B+" => TableColor::Green,
            "C" | "C+" => TableColor::Yellow,
            _ => TableColor::Red,
        };

        table.add_row(vec![
            Cell::new("OVERALL").fg(TableColor::White),
            Cell::new(format!("{} ({:.0})", analysis.grade, analysis.overall_score))
                .fg(grade_color),
            Cell::new(""),
        ]);

        println!("{}", table);

        // Print waterfall if available
        if let Some(ref waterfall) = analysis.waterfall {
            if !waterfall.is_empty() {
                print_waterfall(waterfall);
            }
        } else {
            // Check if waterfall data is embedded in probes
            for probe in &analysis.probes {
                for metric in &probe.metrics {
                    if metric.name == "__waterfall_data" {
                        if let MetricValue::Text(ref json) = metric.value {
                            if let Ok(entries) = serde_json::from_str::<Vec<WaterfallEntry>>(json) {
                                if !entries.is_empty() {
                                    print_waterfall(&entries);
                                }
                            }
                        }
                    }
                }
            }
        }

        // Recommendations
        if !analysis.recommendations.is_empty() {
            println!(
                "\n  {} {}\n",
                "▸".cyan(),
                "Recommendations (by impact)".white().bold()
            );

            for (i, rec) in analysis.recommendations.iter().enumerate() {
                let priority_colored = match rec.priority {
                    crate::types::Priority::High => format!("[{}]", rec.priority).red().bold(),
                    crate::types::Priority::Medium => format!("[{}]", rec.priority).yellow().bold(),
                    crate::types::Priority::Low => format!("[{}]", rec.priority).dimmed().bold(),
                };

                println!(
                    "  {}. {} {}",
                    (i + 1).to_string().dimmed(),
                    priority_colored,
                    rec.message
                );
                println!(
                    "     {} {}",
                    "→".dimmed(),
                    rec.expected_impact.dimmed()
                );
            }
        }

        println!();
    }

    pub fn print_json_summary(analysis: &AnalysisResult) {
        if let Ok(json) = serde_json::to_string_pretty(analysis) {
            println!("{}", json);
        }
    }

    pub fn print_crawl_summary(crawl: &CrawlResult) {
        println!("\n{}", "═".repeat(70).dimmed());
        println!("  {} {}", "CRAWL SUMMARY".white().bold(), format!("({} pages)", crawl.summary.total_pages).dimmed());
        println!("{}", "═".repeat(70).dimmed());

        let mut table = Table::new();
        table.load_preset(UTF8_FULL)
            .apply_modifier(UTF8_ROUND_CORNERS)
            .set_content_arrangement(ContentArrangement::Dynamic)
            .set_width(70);

        table.set_header(vec![
            Cell::new("Page").fg(TableColor::White),
            Cell::new("Score").fg(TableColor::White),
            Cell::new("Grade").fg(TableColor::White),
        ]);

        for page in &crawl.pages {
            let color = if page.overall_score >= 75.0 { TableColor::Green }
                else if page.overall_score >= 50.0 { TableColor::Yellow }
                else { TableColor::Red };

            let short_url = if page.url.len() > 50 {
                format!("{}...", &page.url[..50])
            } else {
                page.url.clone()
            };

            table.add_row(vec![
                Cell::new(short_url),
                Cell::new(format!("{:.0}", page.overall_score)).fg(color),
                Cell::new(&page.grade).fg(color),
            ]);
        }

        let avg_color = if crawl.summary.avg_score >= 75.0 { TableColor::Green }
            else if crawl.summary.avg_score >= 50.0 { TableColor::Yellow }
            else { TableColor::Red };

        table.add_row(vec![
            Cell::new("AVERAGE").fg(TableColor::White),
            Cell::new(format!("{:.0}", crawl.summary.avg_score)).fg(avg_color),
            Cell::new(&crawl.summary.avg_grade).fg(avg_color),
        ]);

        println!("{}", table);

        if let Some(ref best) = crawl.summary.best_page {
            println!("  {} Best:  {}", "★".green(), best);
        }
        if let Some(ref worst) = crawl.summary.worst_page {
            println!("  {} Worst: {}", "★".red(), worst);
        }

        if !crawl.summary.common_issues.is_empty() {
            println!(
                "\n  {} {}\n",
                "▸".cyan(),
                "Common Issues Across Pages".white().bold()
            );
            for issue in &crawl.summary.common_issues {
                println!("    {} {}", "•".yellow(), issue);
            }
        }

        println!();
    }

    pub fn print_json_crawl(crawl: &CrawlResult) {
        if let Ok(json) = serde_json::to_string_pretty(crawl) {
            println!("{}", json);
        }
    }
}

fn print_waterfall(entries: &[WaterfallEntry]) {
    println!(
        "\n  {} {}\n",
        "▸".cyan(),
        "Network Waterfall (top 20 by duration)".white().bold()
    );

    let max_time = entries.iter()
        .map(|e| e.start_ms + e.total_ms)
        .fold(0.0_f64, |a, b| a.max(b));

    let bar_width = 40;

    // Sort by start time, show top 20
    let mut sorted = entries.to_vec();
    sorted.sort_by(|a, b| a.start_ms.partial_cmp(&b.start_ms).unwrap());

    for entry in sorted.iter().take(20) {
        let url_short = truncate_url(&entry.url, 30);
        let type_str = format!("[{}]", entry.resource_type);

        if max_time > 0.0 {
            let start_pos = ((entry.start_ms / max_time) * bar_width as f64) as usize;
            let bar_len = ((entry.total_ms / max_time) * bar_width as f64).max(1.0) as usize;
            let start_pos = start_pos.min(bar_width - 1);
            let bar_len = bar_len.min(bar_width - start_pos);

            let mut bar = String::new();
            for _ in 0..start_pos { bar.push(' '); }

            // Color segments: dns=cyan, connect=blue, tls=magenta, wait=yellow, download=green
            let total = entry.total_ms.max(1.0);
            let dns_chars = ((entry.dns_ms / total) * bar_len as f64).round() as usize;
            let conn_chars = ((entry.connect_ms / total) * bar_len as f64).round() as usize;
            let tls_chars = ((entry.tls_ms / total) * bar_len as f64).round() as usize;
            let wait_chars = ((entry.wait_ms / total) * bar_len as f64).round() as usize;
            let download_chars = bar_len.saturating_sub(dns_chars + conn_chars + tls_chars + wait_chars);

            let bar_str = format!(
                "{}{}{}{}{}",
                "█".repeat(dns_chars).cyan(),
                "█".repeat(conn_chars).blue(),
                "█".repeat(tls_chars).magenta(),
                "█".repeat(wait_chars).yellow(),
                "█".repeat(download_chars).green()
            );

            let size_str = if entry.size_bytes > 0.0 {
                crate::utils::format::format_bytes(entry.size_bytes)
            } else {
                String::new()
            };

            let third_party_indicator = if entry.is_third_party { " 3P".red().to_string() } else { String::new() };

            println!(
                "    {:<30} {:<8} {}{} {}{} {}",
                url_short.dimmed(),
                type_str.dimmed(),
                " ".repeat(start_pos),
                bar_str,
                crate::utils::format::format_duration(entry.total_ms).white(),
                third_party_indicator,
                size_str.dimmed(),
            );
        }
    }

    if entries.len() > 20 {
        println!("    {} ... and {} more resources", "".dimmed(), entries.len() - 20);
    }

    println!(
        "\n    {} {}  {}  {}  {}  {}",
        "Legend:".dimmed(),
        "█ DNS".cyan(),
        "█ Connect".blue(),
        "█ TLS".magenta(),
        "█ Wait".yellow(),
        "█ Download".green()
    );
}

fn truncate_url(url: &str, max: usize) -> String {
    if url.len() <= max {
        url.to_string()
    } else {
        // Try to show just the filename part
        if let Some(idx) = url.rfind('/') {
            let filename = &url[idx+1..];
            if filename.len() <= max {
                return filename.to_string();
            }
        }
        format!("{}...", &url[..max-3])
    }
}

fn calculate_probe_score(probe: &ProbeResult) -> f64 {
    let scored_metrics: Vec<f64> = probe.metrics.iter()
        .filter(|m| !m.name.starts_with("__"))
        .map(|m| match m.score {
            Score::Good => 100.0,
            Score::NeedsWork => 60.0,
            Score::Poor => 20.0,
        })
        .collect();

    if scored_metrics.is_empty() {
        return 50.0;
    }

    scored_metrics.iter().sum::<f64>() / scored_metrics.len() as f64
}

/// Weight multiplier for each probe category.
/// Core Web Vitals get 3x, performance probes 2x, informational 1x.
fn probe_weight(category: &str) -> f64 {
    match category {
        "Core Web Vitals & Runtime" => 3.0,
        "Flutter Web Performance" => 3.0,
        "Network & Transfer" => 2.0,
        "Network Waterfall" => 2.0,
        "Critical Rendering Path" => 2.0,
        "Server & Infrastructure" => 1.5,
        "Unused Code Detection" => 1.5,
        "Resources" => 1.0,
        "Third-Party Analysis" => 1.0,
        "SEO & Discoverability" => 1.0,
        "Accessibility (a11y)" => 1.0,
        "WCAG Compliance" => 1.5,
        _ => 1.0,
    }
}

pub fn calculate_overall_score(probes: &[ProbeResult]) -> (f64, String) {
    if probes.is_empty() {
        return (0.0, "F".to_string());
    }

    let mut weighted_sum = 0.0;
    let mut total_weight = 0.0;

    for probe in probes {
        let score = calculate_probe_score(probe);
        let weight = probe_weight(&probe.category);
        weighted_sum += score * weight;
        total_weight += weight;
    }

    let avg = if total_weight > 0.0 {
        weighted_sum / total_weight
    } else {
        0.0
    };

    let grade = if avg >= 90.0 { "A" }
        else if avg >= 80.0 { "B" }
        else if avg >= 70.0 { "C" }
        else if avg >= 50.0 { "D" }
        else { "F" };

    (avg, grade.to_string())
}

/// Public accessor for probe score (used by history module)
pub fn probe_score_for_history(probe: &ProbeResult) -> f64 {
    calculate_probe_score(probe)
}

pub fn collect_recommendations(probes: &[ProbeResult]) -> Vec<Recommendation> {
    let mut recs: Vec<Recommendation> = Vec::new();

    for probe in probes {
        for metric in &probe.metrics {
            if metric.name.starts_with("__") { continue; }
            if let Some(ref rec_text) = metric.recommendation {
                let priority = match metric.score {
                    Score::Poor => crate::types::Priority::High,
                    Score::NeedsWork => crate::types::Priority::Medium,
                    Score::Good => crate::types::Priority::Low,
                };

                let impact = match metric.score {
                    Score::Poor => format!("Significant improvement expected for {}", metric.name),
                    Score::NeedsWork => format!("Moderate improvement expected for {}", metric.name),
                    Score::Good => format!("Minor improvement for {}", metric.name),
                };

                recs.push(Recommendation {
                    priority,
                    message: rec_text.clone(),
                    expected_impact: impact,
                });
            }
        }
    }

    recs.sort_by(|a, b| a.priority.cmp(&b.priority));
    recs
}
