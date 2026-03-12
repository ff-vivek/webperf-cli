use crate::types::{AnalysisResult, MetricValue, Score};
use colored::*;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiRecommendation {
    pub priority: String,
    pub title: String,
    pub explanation: String,
    pub impact_estimate: String,
    pub implementation: Vec<String>,
    pub code_example: Option<String>,
    pub effort: String,
    pub category: String,
}

// ---------------------------------------------------------------------------
// 1. Context builder
// ---------------------------------------------------------------------------

/// Build a structured prompt from probe results, kept to ~2K tokens.
pub fn build_context(analysis: &AnalysisResult, tech_stack: &str) -> String {
    let mut ctx = String::with_capacity(4096);

    ctx.push_str(&format!(
        "URL: {}\nTimestamp: {}\nDetected tech stack: {}\nOverall score: {:.0}/100 (grade {})\n\n",
        analysis.url, analysis.timestamp, tech_stack, analysis.overall_score, analysis.grade
    ));

    // Probe results
    ctx.push_str("=== Probe Results ===\n");
    for probe in &analysis.probes {
        if let Some(err) = &probe.error {
            ctx.push_str(&format!("[{}] ERROR: {}\n", probe.probe_name, err));
            continue;
        }
        ctx.push_str(&format!("[{}] ({})\n", probe.probe_name, probe.category));
        for m in &probe.metrics {
            if m.name.starts_with("__") {
                continue;
            }
            let score_label = match m.score {
                Score::Good => "good",
                Score::NeedsWork => "needs-work",
                Score::Poor => "POOR",
            };
            let val = match &m.value {
                MetricValue::Number(n) => format!("{:.2}", n),
                MetricValue::Text(s) => s.clone(),
                MetricValue::Bool(b) => b.to_string(),
            };
            ctx.push_str(&format!(
                "  - {} = {} {} [{}]\n",
                m.name, val, m.unit, score_label
            ));
        }
    }

    // Existing recommendations
    if !analysis.recommendations.is_empty() {
        ctx.push_str("\n=== Current Recommendations ===\n");
        for r in &analysis.recommendations {
            ctx.push_str(&format!("[{}] {} (impact: {})\n", r.priority, r.message, r.expected_impact));
        }
    }

    // Top waterfall entries
    if let Some(waterfall) = &analysis.waterfall {
        ctx.push_str("\n=== Top Waterfall Entries (by total_ms) ===\n");
        let mut sorted: Vec<_> = waterfall.iter().collect();
        sorted.sort_by(|a, b| b.total_ms.partial_cmp(&a.total_ms).unwrap_or(std::cmp::Ordering::Equal));
        for entry in sorted.iter().take(10) {
            ctx.push_str(&format!(
                "  {} ({}) – {:.0}ms, {:.0}B, status {}{}\n",
                entry.url,
                entry.resource_type,
                entry.total_ms,
                entry.size_bytes,
                entry.status,
                if entry.is_third_party { " [3P]" } else { "" },
            ));
        }
    }

    // Hard-truncate to keep prompt concise
    if ctx.len() > 8000 {
        ctx.truncate(8000);
        ctx.push_str("\n... (truncated)\n");
    }

    ctx
}

// ---------------------------------------------------------------------------
// 2. System prompts (tech-stack-specific)
// ---------------------------------------------------------------------------

fn system_prompt(tech_stack: &str, detail_level: &str) -> String {
    let count_hint = match detail_level {
        "brief" => "Return exactly the top 3 most impactful recommendations.",
        "comprehensive" => "Return 10 or more recommendations covering all areas.",
        _ => "Return the top 5-7 most impactful recommendations.",
    };

    let stack_guidance = match tech_stack.to_lowercase().as_str() {
        "flutter" => "\
Focus on Flutter web-specific optimisations:\
\n- CanvasKit vs HTML renderer trade-offs (bundle size, rendering fidelity)\
\n- Widget tree depth and rebuild optimisation\
\n- Deferred imports / deferred components to reduce initial load\
\n- Font subsetting with `--tree-shake-icons`\
\n- Service worker caching strategy for `main.dart.js` and CanvasKit WASM\
\n- Minimising Dart-to-JS interop overhead\
\n- Using `flutter build web --release --web-renderer auto`\n",

        "react" | "next" | "nextjs" | "next.js" => "\
Focus on React / Next.js-specific optimisations:\
\n- Code splitting with dynamic `import()` and `React.lazy` / `Suspense`\
\n- Hydration cost reduction (selective hydration, streaming SSR)\
\n- Bundle analysis (tree shaking, avoiding barrel imports)\
\n- Image optimisation with `next/image` or responsive `<picture>`\
\n- Avoiding layout shifts from client-only components\
\n- Route-based prefetching and data-fetching patterns\n",

        _ => "\
Focus on general web performance best practices:\
\n- Largest Contentful Paint (preload hero images, critical CSS)\
\n- Cumulative Layout Shift (dimension attributes, font-display: swap)\
\n- Total Blocking Time (defer non-critical JS, break long tasks)\
\n- Resource hints (preconnect, dns-prefetch, modulepreload)\
\n- Compression (Brotli/gzip), HTTP/2 or HTTP/3 multiplexing\
\n- Caching headers (immutable assets, stale-while-revalidate)\n",
    };

    format!(
        "You are an expert web performance consultant. \
Analyse the performance data provided and return actionable, site-specific recommendations.\n\n\
{stack_guidance}\n\
{count_hint}\n\n\
IMPORTANT: Respond ONLY with a JSON array (no markdown fences, no commentary). \
Each element must have this exact schema:\n\
{{\n  \
  \"priority\": \"critical|high|medium|low\",\n  \
  \"title\": \"short actionable title\",\n  \
  \"explanation\": \"why this matters for THIS specific site\",\n  \
  \"impact_estimate\": \"+5-10 points\",\n  \
  \"implementation\": [\"step 1\", \"step 2\"],\n  \
  \"code_example\": \"optional code snippet or null\",\n  \
  \"effort\": \"quick-win|moderate|significant\",\n  \
  \"category\": \"performance|seo|accessibility|security\"\n\
}}\n\
Return valid JSON only. No extra text."
    )
}

// ---------------------------------------------------------------------------
// 3. Claude CLI client (uses `claude -p` — no API key needed)
// ---------------------------------------------------------------------------

/// Fetch AI-powered recommendations by shelling out to the Claude CLI.
///
/// Uses `claude -p --output-format json --model <model> --system-prompt <sys>`
/// which leverages the user's existing Claude Code authentication.
pub async fn get_ai_recommendations(
    analysis: &AnalysisResult,
    tech_stack: &str,
    model: &str,
    detail_level: &str,
) -> anyhow::Result<Vec<AiRecommendation>> {
    let context = build_context(analysis, tech_stack);
    let sys_prompt = system_prompt(tech_stack, detail_level);

    // Shell out to `claude -p` in non-interactive print mode
    // Pipe context via stdin (avoids arg length limits)
    // Unset CLAUDECODE env var to avoid "nested session" error when run from within Claude Code
    let mut child = tokio::process::Command::new("claude")
        .args([
            "-p",
            "--output-format", "text",
            "--model", model,
            "--system-prompt", &sys_prompt,
            "--no-session-persistence",
            "--allowedTools", "",
        ])
        .env_remove("CLAUDECODE")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                anyhow::anyhow!(
                    "Claude CLI not found. Install it with: npm install -g @anthropic-ai/claude-code"
                )
            } else {
                anyhow::anyhow!("Failed to run Claude CLI: {e}")
            }
        })?;

    // Write context to stdin
    if let Some(mut stdin) = child.stdin.take() {
        use tokio::io::AsyncWriteExt;
        stdin.write_all(context.as_bytes()).await?;
        // drop stdin to signal EOF
    }

    let output = child.wait_with_output().await
        .map_err(|e| anyhow::anyhow!("Failed to wait for Claude CLI: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(anyhow::anyhow!(
            "Claude CLI exited with {}: {}",
            output.status,
            stderr.trim()
        ));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_recommendations(&stdout)
}

/// Check if Claude CLI is available on the system.
pub fn is_claude_cli_available() -> bool {
    std::process::Command::new("claude")
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// 4. Response parsing
// ---------------------------------------------------------------------------

/// Parse the recommendation JSON from Claude's response text.
///
/// The model is instructed to return raw JSON, but sometimes wraps it in
/// markdown code fences. We handle both cases.
fn parse_recommendations(text: &str) -> anyhow::Result<Vec<AiRecommendation>> {
    let trimmed = text.trim();

    // Try direct parse first
    if let Ok(recs) = serde_json::from_str::<Vec<AiRecommendation>>(trimmed) {
        return Ok(recs);
    }

    // Strip markdown code fences and retry
    let stripped = strip_code_fences(trimmed);
    if let Ok(recs) = serde_json::from_str::<Vec<AiRecommendation>>(&stripped) {
        return Ok(recs);
    }

    // Last resort: find the first JSON array in the text
    if let Some(start) = trimmed.find('[') {
        if let Some(end) = trimmed.rfind(']') {
            let slice = &trimmed[start..=end];
            if let Ok(recs) = serde_json::from_str::<Vec<AiRecommendation>>(slice) {
                return Ok(recs);
            }
        }
    }

    Err(anyhow::anyhow!(
        "Could not parse AI recommendations from response. Raw text:\n{trimmed}"
    ))
}

/// Remove markdown ```json ... ``` fences.
fn strip_code_fences(text: &str) -> String {
    let mut s = text.to_string();
    if let Some(pos) = s.find("```") {
        let end_of_fence = s[pos..].find('\n').map(|i| pos + i + 1).unwrap_or(pos + 3);
        s = s[end_of_fence..].to_string();
    }
    if let Some(pos) = s.rfind("```") {
        s = s[..pos].to_string();
    }
    s.trim().to_string()
}

// ---------------------------------------------------------------------------
// 5. Display function
// ---------------------------------------------------------------------------

/// Pretty-print AI recommendations to the terminal.
pub fn print_ai_recommendations(recs: &[AiRecommendation], json_mode: bool) {
    if json_mode {
        match serde_json::to_string_pretty(recs) {
            Ok(json) => println!("{}", json),
            Err(e) => eprintln!("Failed to serialise recommendations: {e}"),
        }
        return;
    }

    if recs.is_empty() {
        println!("\n  {} No AI recommendations returned.", "!".yellow());
        return;
    }

    println!(
        "\n{}",
        "  ╭─────────────────────────────────────────────────────╮"
            .bright_cyan()
    );
    println!(
        "  {}  {}  {}",
        "│".bright_cyan(),
        "AI-Powered Recommendations (by Claude)".white().bold(),
        "│".bright_cyan()
    );
    println!(
        "{}",
        "  ╰─────────────────────────────────────────────────────╯"
            .bright_cyan()
    );

    for (i, rec) in recs.iter().enumerate() {
        let priority_badge = match rec.priority.to_lowercase().as_str() {
            "critical" => format!(" {} ", "CRITICAL").on_red().white().bold(),
            "high" => format!(" {} ", "HIGH").on_truecolor(255, 140, 0).white().bold(),
            "medium" => format!(" {} ", "MEDIUM").on_yellow().black().bold(),
            "low" => format!(" {} ", "LOW").on_bright_blue().white().bold(),
            _ => format!(" {} ", rec.priority.to_uppercase()).dimmed(),
        };

        let effort_tag = match rec.effort.to_lowercase().as_str() {
            "quick-win" => "quick-win".green(),
            "moderate" => "moderate".yellow(),
            "significant" => "significant".red(),
            _ => rec.effort.normal(),
        };

        let category_tag = format!("[{}]", rec.category).dimmed();

        // Title line
        println!(
            "\n  {} {}  {}  {}  {}",
            format!("{}.", i + 1).bright_white().bold(),
            priority_badge,
            rec.title.white().bold(),
            effort_tag,
            category_tag,
        );

        // Explanation
        println!("     {}", rec.explanation.bright_white());

        // Impact estimate
        println!(
            "     {} {}",
            "Impact:".dimmed(),
            rec.impact_estimate.bright_green()
        );

        // Implementation steps
        if !rec.implementation.is_empty() {
            println!("     {}", "Steps:".dimmed());
            for step in &rec.implementation {
                println!("       {} {}", "-".dimmed(), step);
            }
        }

        // Code example
        if let Some(code) = &rec.code_example {
            if !code.is_empty() && code != "null" {
                println!("     {}", "Example:".dimmed());
                for line in code.lines() {
                    println!("       {}", line.bright_black());
                }
            }
        }
    }

    println!();
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::*;

    fn sample_analysis() -> AnalysisResult {
        AnalysisResult {
            url: "https://example.com".to_string(),
            timestamp: "2026-03-11T00:00:00Z".to_string(),
            probes: vec![ProbeResult {
                probe_name: "lighthouse".to_string(),
                category: "performance".to_string(),
                metrics: vec![MetricResult {
                    name: "LCP".to_string(),
                    value: MetricValue::Number(3200.0),
                    unit: "ms".to_string(),
                    score: Score::NeedsWork,
                    recommendation: Some("Optimise LCP".to_string()),
                }],
                duration_ms: 5000,
                error: None,
            }],
            overall_score: 62.0,
            grade: "C".to_string(),
            recommendations: vec![Recommendation {
                priority: Priority::High,
                message: "Reduce LCP".to_string(),
                expected_impact: "+10 points".to_string(),
            }],
            ai_recommendations: None,
            waterfall: None,
            screenshots: None,
        }
    }

    #[test]
    fn test_build_context_contains_key_info() {
        let analysis = sample_analysis();
        let ctx = build_context(&analysis, "react");
        assert!(ctx.contains("https://example.com"));
        assert!(ctx.contains("react"));
        assert!(ctx.contains("62"));
        assert!(ctx.contains("LCP"));
    }

    #[test]
    fn test_system_prompt_flutter() {
        let prompt = system_prompt("flutter", "brief");
        assert!(prompt.contains("CanvasKit"));
        assert!(prompt.contains("top 3"));
    }

    #[test]
    fn test_system_prompt_react() {
        let prompt = system_prompt("react", "standard");
        assert!(prompt.contains("React.lazy"));
        assert!(prompt.contains("5-7"));
    }

    #[test]
    fn test_system_prompt_generic() {
        let prompt = system_prompt("generic", "comprehensive");
        assert!(prompt.contains("Largest Contentful Paint"));
        assert!(prompt.contains("10 or more"));
    }

    #[test]
    fn test_parse_raw_json() {
        let raw = r#"[{"priority":"high","title":"Preload hero image","explanation":"LCP is slow","impact_estimate":"+10","implementation":["add preload"],"code_example":null,"effort":"quick-win","category":"performance"}]"#;
        let recs = parse_recommendations(raw).unwrap();
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].title, "Preload hero image");
    }

    #[test]
    fn test_parse_fenced_json() {
        let raw = "```json\n[{\"priority\":\"medium\",\"title\":\"Test\",\"explanation\":\"x\",\"impact_estimate\":\"+5\",\"implementation\":[],\"code_example\":null,\"effort\":\"moderate\",\"category\":\"seo\"}]\n```";
        let recs = parse_recommendations(raw).unwrap();
        assert_eq!(recs.len(), 1);
    }

    #[test]
    fn test_parse_with_surrounding_text() {
        let raw = "Here are my recommendations:\n[{\"priority\":\"low\",\"title\":\"T\",\"explanation\":\"e\",\"impact_estimate\":\"+1\",\"implementation\":[],\"code_example\":null,\"effort\":\"quick-win\",\"category\":\"performance\"}]\nHope this helps!";
        let recs = parse_recommendations(raw).unwrap();
        assert_eq!(recs.len(), 1);
    }

    #[test]
    fn test_strip_code_fences() {
        let input = "```json\n[1,2,3]\n```";
        assert_eq!(strip_code_fences(input), "[1,2,3]");
    }

    #[test]
    fn test_claude_cli_check() {
        // This just tests that the function doesn't panic
        let _ = is_claude_cli_available();
    }
}
