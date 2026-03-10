use anyhow::{Context, Result};
use chrono::Utc;
use colored::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use url::Url;

// ── Data structures ────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub url: String,
    pub timestamp: String,
    pub overall_score: f64,
    pub grade: String,
    pub probe_scores: Vec<ProbeScore>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProbeScore {
    pub name: String,
    pub score: f64,
}

// ── Sparkline helpers ──────────────────────────────────────────────

const SPARK_CHARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

/// Map a score in 0..=100 to one of the 8 sparkline block characters.
fn spark_char(score: f64) -> char {
    let clamped = score.clamp(0.0, 100.0);
    // index 0..7  –  divide the 0-100 range into 8 buckets
    let idx = ((clamped / 100.0) * 7.0).round() as usize;
    SPARK_CHARS[idx.min(7)]
}

/// Build a sparkline string from a slice of scores.
fn sparkline(scores: &[f64]) -> String {
    scores.iter().map(|s| spark_char(*s)).collect()
}

/// Determine trend arrow by comparing the average of the last 3 runs to the
/// previous 3 runs. Returns ↑ (improving), ↓ (degrading), or → (stable).
fn trend_arrow(scores: &[f64]) -> &'static str {
    if scores.len() < 2 {
        return "→";
    }

    let recent_n = scores.len().min(3);
    let recent_avg: f64 =
        scores[scores.len() - recent_n..].iter().sum::<f64>() / recent_n as f64;

    let prev_end = scores.len().saturating_sub(recent_n);
    if prev_end == 0 {
        return "→";
    }
    let prev_n = prev_end.min(3);
    let prev_start = prev_end - prev_n;
    let prev_avg: f64 =
        scores[prev_start..prev_end].iter().sum::<f64>() / prev_n as f64;

    let diff = recent_avg - prev_avg;
    if diff > 2.0 {
        "↑"
    } else if diff < -2.0 {
        "↓"
    } else {
        "→"
    }
}

// ── Path helpers ───────────────────────────────────────────────────

/// Extract the domain (host) from a URL string.
fn domain_from_url(raw_url: &str) -> Result<String> {
    let normalized = if !raw_url.contains("://") {
        format!("https://{}", raw_url)
    } else {
        raw_url.to_string()
    };
    let parsed = Url::parse(&normalized).context("Invalid URL")?;
    parsed
        .host_str()
        .map(|h| h.to_string())
        .ok_or_else(|| anyhow::anyhow!("URL has no host"))
}

/// Return the history directory for a given domain: `~/.webperf/history/<domain>/`
fn history_dir(domain: &str) -> Result<PathBuf> {
    let home = dirs::home_dir().context("Could not determine home directory")?;
    Ok(home.join(".webperf").join("history").join(domain))
}

// ── Public API ─────────────────────────────────────────────────────

/// Save an analysis result to the history store.
///
/// Writes a JSON file to `~/.webperf/history/<domain>/<timestamp>.json`.
pub fn save_to_history(
    url: &str,
    overall_score: f64,
    grade: &str,
    probe_scores: Vec<ProbeScore>,
) -> Result<()> {
    let domain = domain_from_url(url)?;
    let dir = history_dir(&domain)?;
    fs::create_dir_all(&dir)
        .with_context(|| format!("Failed to create history directory: {}", dir.display()))?;

    let now = Utc::now();
    let timestamp = now.format("%Y-%m-%dT%H-%M-%S").to_string();

    let entry = HistoryEntry {
        url: url.to_string(),
        timestamp: now.to_rfc3339(),
        overall_score,
        grade: grade.to_string(),
        probe_scores,
    };

    let file_path = dir.join(format!("{}.json", timestamp));
    let json = serde_json::to_string_pretty(&entry)
        .context("Failed to serialize history entry")?;
    fs::write(&file_path, json)
        .with_context(|| format!("Failed to write history file: {}", file_path.display()))?;

    Ok(())
}

/// Load all history entries for a URL, sorted by timestamp (oldest first).
pub fn load_history(url: &str) -> Result<Vec<HistoryEntry>> {
    let domain = domain_from_url(url)?;
    let dir = history_dir(&domain)?;

    if !dir.exists() {
        return Ok(Vec::new());
    }

    let mut entries: Vec<HistoryEntry> = Vec::new();

    for item in fs::read_dir(&dir).context("Failed to read history directory")? {
        let item = item?;
        let path = item.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let content = fs::read_to_string(&path)
            .with_context(|| format!("Failed to read {}", path.display()))?;
        match serde_json::from_str::<HistoryEntry>(&content) {
            Ok(entry) => entries.push(entry),
            Err(e) => {
                eprintln!(
                    "  {} Skipping malformed history file {}: {}",
                    "⚠".yellow(),
                    path.display(),
                    e
                );
            }
        }
    }

    // Sort by timestamp string (RFC 3339 is lexicographically sortable)
    entries.sort_by(|a, b| a.timestamp.cmp(&b.timestamp));

    Ok(entries)
}

/// Print a formatted history report with sparklines and trend indicators.
///
/// Shows the last `max_runs` entries (default 20).
pub fn print_history(url: &str) -> Result<()> {
    print_history_n(url, 20)
}

/// Print history, showing at most `max_runs` entries.
pub fn print_history_n(url: &str, max_runs: usize) -> Result<()> {
    let all_entries = load_history(url)?;

    if all_entries.is_empty() {
        println!("  {} No history found for {}", "ℹ".blue(), url.white().bold());
        return Ok(());
    }

    let domain = domain_from_url(url)?;
    let entries: &[HistoryEntry] = if all_entries.len() > max_runs {
        &all_entries[all_entries.len() - max_runs..]
    } else {
        &all_entries
    };

    let scores: Vec<f64> = entries.iter().map(|e| e.overall_score).collect();

    let best = scores.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let worst = scores.iter().cloned().fold(f64::INFINITY, f64::min);
    let avg = scores.iter().sum::<f64>() / scores.len() as f64;

    // ── Header ─────────────────────────────────────────────────────
    println!();
    println!(
        "  {} {}",
        "History for".white().bold(),
        domain.cyan().bold()
    );
    println!(
        "  {} runs recorded (showing last {})",
        all_entries.len(),
        entries.len()
    );
    println!();

    // ── Overall sparkline ──────────────────────────────────────────
    let spark = sparkline(&scores);
    let trend = trend_arrow(&scores);
    let trend_colored = match trend {
        "↑" => trend.green().bold(),
        "↓" => trend.red().bold(),
        _ => trend.white().bold(),
    };

    println!(
        "  {} {} {}  {}",
        "Score:".white().bold(),
        spark,
        trend_colored,
        format_score_summary(best, worst, avg),
    );
    println!();

    // ── Per-run table ──────────────────────────────────────────────
    println!("  {}", "Run history:".white().bold());

    for entry in entries {
        let ts_display = &entry.timestamp[..19]; // trim sub-second / tz info
        let score_str = format!("{:5.1}", entry.overall_score);
        let grade_str = format!("[{}]", entry.grade);

        let colored_score = color_by_score(&score_str, entry.overall_score);
        let colored_grade = color_by_score(&grade_str, entry.overall_score);
        let bar = spark_char(entry.overall_score);

        println!(
            "    {} {} {} {}",
            ts_display.dimmed(),
            colored_score,
            colored_grade,
            bar.to_string().dimmed(),
        );
    }

    println!();

    // ── Per-probe trends ───────────────────────────────────────────
    let probe_names = collect_probe_names(entries);
    if !probe_names.is_empty() {
        println!("  {}", "Probe trends:".white().bold());

        for probe_name in &probe_names {
            let probe_scores: Vec<f64> = entries
                .iter()
                .filter_map(|e| {
                    e.probe_scores
                        .iter()
                        .find(|p| &p.name == probe_name)
                        .map(|p| p.score)
                })
                .collect();

            if probe_scores.is_empty() {
                continue;
            }

            let spark = sparkline(&probe_scores);
            let trend = trend_arrow(&probe_scores);
            let trend_colored = match trend {
                "↑" => trend.green(),
                "↓" => trend.red(),
                _ => trend.white(),
            };
            let last = *probe_scores.last().unwrap();
            let score_display = format!("{:5.1}", last);
            let colored = color_by_score(&score_display, last);

            println!(
                "    {:<20} {} {} {}",
                probe_name.white(),
                spark,
                trend_colored,
                colored,
            );
        }

        println!();
    }

    Ok(())
}

// ── Internal helpers ───────────────────────────────────────────────

fn color_by_score(text: &str, score: f64) -> ColoredString {
    if score >= 75.0 {
        text.green()
    } else if score >= 50.0 {
        text.yellow()
    } else {
        text.red()
    }
}

fn format_score_summary(best: f64, worst: f64, avg: f64) -> String {
    format!(
        "best {} / worst {} / avg {:.1}",
        format!("{:.1}", best).green(),
        format!("{:.1}", worst).red(),
        avg
    )
}

/// Collect unique probe names in the order they first appear.
fn collect_probe_names(entries: &[HistoryEntry]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for entry in entries {
        for ps in &entry.probe_scores {
            if !names.contains(&ps.name) {
                names.push(ps.name.clone());
            }
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_spark_char_range() {
        assert_eq!(spark_char(0.0), '▁');
        assert_eq!(spark_char(100.0), '█');
        assert_eq!(spark_char(50.0), '▄');
    }

    #[test]
    fn test_sparkline_builds_string() {
        let scores = vec![0.0, 25.0, 50.0, 75.0, 100.0];
        let s = sparkline(&scores);
        assert_eq!(s.chars().count(), 5);
    }

    #[test]
    fn test_trend_arrow_improving() {
        let scores = vec![30.0, 32.0, 35.0, 50.0, 55.0, 60.0];
        assert_eq!(trend_arrow(&scores), "↑");
    }

    #[test]
    fn test_trend_arrow_degrading() {
        let scores = vec![80.0, 78.0, 75.0, 50.0, 45.0, 40.0];
        assert_eq!(trend_arrow(&scores), "↓");
    }

    #[test]
    fn test_trend_arrow_stable() {
        let scores = vec![50.0, 50.0, 50.0, 50.0, 50.0, 50.0];
        assert_eq!(trend_arrow(&scores), "→");
    }

    #[test]
    fn test_trend_arrow_single_entry() {
        assert_eq!(trend_arrow(&[75.0]), "→");
    }

    #[test]
    fn test_domain_from_url_full() {
        assert_eq!(domain_from_url("https://example.com/path").unwrap(), "example.com");
    }

    #[test]
    fn test_domain_from_url_bare() {
        assert_eq!(domain_from_url("example.com").unwrap(), "example.com");
    }

    #[test]
    fn test_collect_probe_names_preserves_order() {
        let entries = vec![
            HistoryEntry {
                url: "https://example.com".into(),
                timestamp: "2026-01-01T00:00:00Z".into(),
                overall_score: 80.0,
                grade: "B".into(),
                probe_scores: vec![
                    ProbeScore { name: "network".into(), score: 85.0 },
                    ProbeScore { name: "server".into(), score: 70.0 },
                ],
            },
            HistoryEntry {
                url: "https://example.com".into(),
                timestamp: "2026-01-02T00:00:00Z".into(),
                overall_score: 82.0,
                grade: "B".into(),
                probe_scores: vec![
                    ProbeScore { name: "server".into(), score: 72.0 },
                    ProbeScore { name: "browser".into(), score: 90.0 },
                ],
            },
        ];
        let names = collect_probe_names(&entries);
        assert_eq!(names, vec!["network", "server", "browser"]);
    }
}
