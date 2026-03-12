mod ab;
mod ai_recs;
mod config;
mod crawler;
mod history;
mod html_report;
mod orchestrator;
mod probes;
mod renderer;
mod rules_engine;
mod screenshots;
mod stability;
mod throttle;
mod types;
mod utils;
mod warm;

use clap::Parser;
use colored::*;
use crawler::Crawler;
use orchestrator::Orchestrator;
use renderer::{calculate_overall_score, collect_recommendations, Renderer};
use types::AnalysisResult;
use url::Url;

#[derive(Parser, Debug)]
#[command(
    name = "webperf",
    about = "Real-time website performance analyzer — measures Core Web Vitals, network waterfall, code coverage, critical rendering path, third-party impact, SEO, accessibility, and more.",
    version,
    after_help = "Examples:
  webperf https://example.com
  webperf https://google.com --json
  webperf https://example.com --format html --output report.html
  webperf https://example.com --budget 80
  webperf https://example.com --crawl --depth 2 --max-pages 5
  webperf https://example.com --probes network,browser,seo,accessibility
  webperf https://example.com --region eu-west,ap-south
  webperf https://example.com --lighthouse
  webperf https://example.com --throttle slow3g
  webperf https://example.com --watch 30
  webperf https://example.com --history
  webperf https://example.com --wcag
  webperf https://example.com --wcag aaa
  webperf https://example.com --ab https://staging.example.com --iterations 5
  webperf https://example.com --ai
  webperf https://example.com --ai --ai-detail comprehensive --ai-model claude-opus-4-6
  webperf https://example.com --warm
  webperf https://example.com --config ./webperf.toml"
)]
struct Cli {
    /// URL to analyze
    url: String,

    /// Output results as JSON (shorthand for --format json)
    #[arg(long, default_value_t = false)]
    json: bool,

    /// Output format: text, json, html (default: text)
    #[arg(long)]
    format: Option<String>,

    /// Path to config file (default: ./webperf.toml or ~/.config/webperf/config.toml)
    #[arg(long)]
    config: Option<String>,

    /// Timeout per probe in seconds
    #[arg(long, default_value_t = 30)]
    timeout: u64,

    /// Minimum score threshold — exits with code 1 if below (for CI)
    #[arg(long)]
    budget: Option<f64>,

    /// Run only specific probes (comma-separated: network,browser,resource,server,critical,waterfall,coverage,third-party,seo,accessibility,flutter)
    #[arg(long, value_delimiter = ',')]
    probes: Option<Vec<String>>,

    /// Save results to a file (JSON format)
    #[arg(long)]
    output: Option<String>,

    /// Crawl mode: follow internal links and analyze multiple pages
    #[arg(long, default_value_t = false)]
    crawl: bool,

    /// Max crawl depth (requires --crawl)
    #[arg(long, default_value_t = 2)]
    depth: u32,

    /// Max pages to crawl (requires --crawl)
    #[arg(long, default_value_t = 5)]
    max_pages: usize,

    /// Simulate geographic regions (comma-separated: us-east,eu-west,ap-south,ap-east,au,etc.)
    #[arg(long, value_delimiter = ',')]
    region: Option<Vec<String>>,

    /// Run Lighthouse CLI alongside and compare scores (requires lighthouse installed)
    #[arg(long, default_value_t = false)]
    lighthouse: bool,

    /// Force Flutter Web probe (auto-detected by default; use --no-flutter to skip)
    #[arg(long, default_value_t = false)]
    flutter: bool,

    /// Skip Flutter auto-detection
    #[arg(long, default_value_t = false)]
    no_flutter: bool,

    /// Network throttling preset: slow3g, fast3g, 4g, cable
    #[arg(long)]
    throttle: Option<String>,

    /// Watch mode: re-run analysis every N seconds (live dashboard)
    #[arg(long)]
    watch: Option<u64>,

    /// Show performance history for this URL
    #[arg(long, default_value_t = false)]
    history: bool,

    /// Capture screenshots at page lifecycle moments into this directory
    #[arg(long)]
    screenshots: Option<String>,

    /// Run WCAG compliance audit (level: a, aa, aaa; default: aa)
    #[arg(long)]
    wcag: Option<Option<String>>,

    /// A/B compare two URLs: provide second URL (runs --iterations times each)
    #[arg(long)]
    ab: Option<String>,

    /// Number of iterations for A/B testing (default: 3)
    #[arg(long, default_value_t = 3)]
    iterations: usize,

    /// Enable AI-powered recommendations via Claude API (requires ANTHROPIC_API_KEY env var)
    #[arg(long, default_value_t = false)]
    ai: bool,

    /// Claude model for AI recommendations (default: claude-sonnet-4-6)
    #[arg(long, default_value = "claude-sonnet-4-6")]
    ai_model: String,

    /// AI recommendation detail level: brief (top 3), standard (top 5-7), comprehensive (top 10+)
    #[arg(long, default_value = "standard")]
    ai_detail: String,

    /// Warm/cached mode: load the page twice — first to fill cache, then measure repeat-visit performance
    #[arg(long, default_value_t = false)]
    warm: bool,
}

#[tokio::main]
async fn main() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

    let cli = Cli::parse();

    // Load config file (CLI flags override config values)
    let cfg = if let Some(ref path) = cli.config {
        if let Ok(content) = std::fs::read_to_string(path) {
            match toml::from_str::<config::Config>(&content) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("{} Failed to parse config {}: {}", "Error:".red().bold(), path, e);
                    std::process::exit(1);
                }
            }
        } else {
            eprintln!("{} Cannot read config file: {}", "Error:".red().bold(), path);
            std::process::exit(1);
        }
    } else {
        config::Config::load()
    };

    // Merge CLI + config: CLI wins
    let timeout = cli.timeout.max(cfg.timeout.unwrap_or(30));
    let budget = cli.budget.or(cfg.budget);
    let output_format = if cli.json {
        "json".to_string()
    } else {
        cli.format.clone().or(cfg.format.clone()).unwrap_or_else(|| "text".to_string())
    };
    let json_mode = output_format == "json";
    let probe_filter = cli.probes.clone().or(cfg.probes.clone());
    let regions = cli.region.clone().or(cfg.regions.clone());
    let lighthouse = cli.lighthouse || cfg.lighthouse.unwrap_or(false);

    // Validate URL — catch double protocols like https://https://
    let url = if !cli.url.starts_with("http://") && !cli.url.starts_with("https://") {
        format!("https://{}", cli.url)
    } else {
        cli.url.clone()
    };

    if Url::parse(&url).is_err() {
        eprintln!("{} Invalid URL: {}", "Error:".red().bold(), cli.url);
        std::process::exit(1);
    }

    // Detect double-protocol URLs (e.g., https://https://example.com)
    if let Ok(parsed) = Url::parse(&url) {
        let path = parsed.path();
        let host = parsed.host_str().unwrap_or("");
        if host == "http" || host == "https" || (path.starts_with("//") && host.len() <= 5) {
            // Extract the real domain from the path (e.g., //betterdropdown.web.app → betterdropdown.web.app)
            let real_domain = path.trim_start_matches('/');
            eprintln!(
                "{} URL appears to have a double protocol: {}",
                "Error:".red().bold(),
                url
            );
            if !real_domain.is_empty() {
                eprintln!("  {} Did you mean: https://{}",
                    "Hint:".yellow().bold(),
                    real_domain
                );
            }
            std::process::exit(1);
        }
    }

    // Validate conflicting modes
    if cli.crawl && cli.watch.is_some() {
        eprintln!(
            "{} --crawl and --watch cannot be used together. Choose one mode.",
            "Error:".red().bold()
        );
        std::process::exit(1);
    }

    // Setup network throttling (global, applies to all CDP probes)
    if let Some(ref throttle_name) = cli.throttle {
        if let Some(profile) = throttle::get_profile(throttle_name) {
            if !json_mode {
                println!(
                    "  {} Throttle: {} (↓{:.0}kbps ↑{:.0}kbps +{:.0}ms latency, {:.0}x CPU)",
                    "⚡".yellow(),
                    profile.name,
                    profile.download_throughput * 8.0 / 1024.0,
                    profile.upload_throughput * 8.0 / 1024.0,
                    profile.latency,
                    profile.cpu_slowdown,
                );
            }
            throttle::set_global(Some(profile));
        } else {
            eprintln!(
                "{} Unknown throttle profile '{}'. Available: {}",
                "Error:".red().bold(),
                throttle_name,
                throttle::available_profiles().join(", ")
            );
            std::process::exit(1);
        }
    } else {
        throttle::set_global(None);
    }

    // Setup warm (cached) mode
    warm::set_global(cli.warm);

    // Setup screenshot capture directory
    if let Some(ref dir) = cli.screenshots {
        let path = std::path::PathBuf::from(dir);
        if !path.exists() {
            std::fs::create_dir_all(&path).expect("Failed to create screenshots directory");
        }
        if !json_mode {
            println!("  {} Screenshots: {}", "📸".to_string().dimmed(), dir);
        }
        screenshots::set_dir(Some(path));
    } else {
        screenshots::set_dir(None);
    }

    // Parse WCAG level if requested
    let wcag_level = match &cli.wcag {
        Some(Some(level_str)) => {
            match level_str.to_lowercase().as_str() {
                "a" => Some(probes::wcag::WcagLevel::A),
                "aa" => Some(probes::wcag::WcagLevel::AA),
                "aaa" => Some(probes::wcag::WcagLevel::AAA),
                _ => {
                    eprintln!("{} Unknown WCAG level '{}'. Available: a, aa, aaa", "Error:".red().bold(), level_str);
                    std::process::exit(1);
                }
            }
        }
        Some(None) => Some(probes::wcag::WcagLevel::AA), // --wcag without value defaults to AA
        None => None,
    };

    if wcag_level.is_some() && !json_mode {
        let level_name = match wcag_level.unwrap() {
            probes::wcag::WcagLevel::A => "A",
            probes::wcag::WcagLevel::AA => "AA",
            probes::wcag::WcagLevel::AAA => "AAA",
        };
        println!("  {} WCAG {} compliance audit enabled", "♿".to_string().dimmed(), level_name);
    }

    // Validate AI mode
    if cli.ai {
        if !ai_recs::is_claude_cli_available() {
            eprintln!(
                "{} --ai requires Claude CLI. Install it with:",
                "Error:".red().bold()
            );
            eprintln!("  npm install -g @anthropic-ai/claude-code");
            std::process::exit(1);
        }
        if !["brief", "standard", "comprehensive"].contains(&cli.ai_detail.as_str()) {
            eprintln!(
                "{} Unknown --ai-detail '{}'. Available: brief, standard, comprehensive",
                "Error:".red().bold(),
                cli.ai_detail
            );
            std::process::exit(1);
        }
        if !json_mode {
            println!("  {} AI recommendations via Claude CLI (model: {}, detail: {})",
                "🤖".to_string().dimmed(),
                cli.ai_model.cyan(),
                cli.ai_detail.cyan()
            );
        }
    }

    // History mode: show history and exit
    if cli.history {
        if let Err(e) = history::print_history(&url) {
            eprintln!("{} {}", "Error:".red().bold(), e);
            std::process::exit(1);
        }
        return;
    }

    // A/B comparison mode
    if let Some(ref url_b) = cli.ab {
        let url_b = if !url_b.starts_with("http://") && !url_b.starts_with("https://") {
            format!("https://{}", url_b)
        } else {
            url_b.clone()
        };

        if Url::parse(&url_b).is_err() {
            eprintln!("{} Invalid URL B: {}", "Error:".red().bold(), url_b);
            std::process::exit(1);
        }

        let iterations = cli.iterations.max(2); // minimum 2 iterations for statistics

        if !json_mode {
            println!();
            println!("  {}  {}  {}", "WebPerf CLI".cyan().bold(), "v0.2.0".dimmed(), "A/B COMPARISON".yellow().bold());
            println!("  {} A: {}", "URL".white(), url.cyan().underline());
            println!("  {} B: {}", "URL".white(), url_b.cyan().underline());
            println!("  {} {} iterations each", "Runs".white(), iterations);
            println!("{}", "─".repeat(70).dimmed());
        }

        let mut results_a = Vec::new();
        let mut results_b = Vec::new();

        for i in 1..=iterations {
            if !json_mode {
                println!("  {} Iteration {}/{} — URL A...", "▸".cyan(), i, iterations);
            }
            results_a.push(run_single_analysis(
                &url, timeout, &probe_filter, &regions, lighthouse,
                cli.flutter, cli.no_flutter, true, "text", wcag_level,
            ).await);

            if !json_mode {
                println!("  {} Iteration {}/{} — URL B...", "▸".cyan(), i, iterations);
            }
            results_b.push(run_single_analysis(
                &url_b, timeout, &probe_filter, &regions, lighthouse,
                cli.flutter, cli.no_flutter, true, "text", wcag_level,
            ).await);
        }

        let ab_result = ab::analyze_ab(results_a, results_b);

        if json_mode {
            if let Ok(json) = serde_json::to_string_pretty(&ab_result) {
                println!("{}", json);
            }
        } else {
            ab::print_ab_results(&ab_result);
        }

        if let Some(ref path) = cli.output {
            if let Ok(json) = serde_json::to_string_pretty(&ab_result) {
                if let Err(e) = std::fs::write(path, json) {
                    eprintln!("{} Failed to write output: {}", "Error:".red().bold(), e);
                } else if !json_mode {
                    println!("  {} Saved to {}", "✓".green(), path.cyan());
                }
            }
        }

        return;
    }

    if cli.crawl {
        // Multi-page crawl mode
        let crawl_opts = crawler::CrawlOptions {
            force_flutter: cli.flutter,
            no_flutter: cli.no_flutter,
            lighthouse,
            wcag_level,
        };
        let crawler = Crawler::new(cli.depth, cli.max_pages, timeout, json_mode, crawl_opts);
        let crawl_result = crawler.crawl(&url).await;

        if json_mode {
            Renderer::print_json_crawl(&crawl_result);
        } else {
            Renderer::print_crawl_summary(&crawl_result);

            // AI-powered recommendations for crawl (analyze first page as representative)
            if cli.ai {
                if let Some(first_page) = crawl_result.pages.first() {
                    let tech_stack = rules_engine::detect_tech_stack(&first_page.probes);
                    println!(
                        "\n  {} {}",
                        "◉".cyan(),
                        "Fetching AI-powered recommendations for crawl...".dimmed()
                    );
                    match ai_recs::get_ai_recommendations(
                        first_page,
                        &tech_stack,
                        &cli.ai_model,
                        &cli.ai_detail,
                    ).await {
                        Ok(ai_recommendations) => {
                            ai_recs::print_ai_recommendations(&ai_recommendations, false);
                        }
                        Err(e) => {
                            eprintln!(
                                "  {} AI recommendations failed: {}",
                                "⚠".yellow(),
                                e
                            );
                        }
                    }
                }
            }
        }

        // Save to file if requested
        if let Some(ref path) = cli.output {
            if let Ok(json) = serde_json::to_string_pretty(&crawl_result) {
                if let Err(e) = std::fs::write(path, json) {
                    eprintln!("{} Failed to write output: {}", "Error:".red().bold(), e);
                } else if !json_mode {
                    println!("  {} Saved to {}", "✓".green(), path.cyan());
                }
            }
        }

        // Budget check (on average score)
        if let Some(budget) = budget {
            if crawl_result.summary.avg_score < budget {
                eprintln!(
                    "{} Average score {:.0} is below budget {:.0}",
                    "FAIL:".red().bold(),
                    crawl_result.summary.avg_score,
                    budget
                );
                std::process::exit(1);
            }
        }
    } else if let Some(interval) = cli.watch {
        // Watch mode: repeated analysis with live dashboard
        let interval_secs = interval.max(10); // minimum 10s
        let mut run_count = 0u64;

        loop {
            run_count += 1;

            // Clear screen
            print!("\x1B[2J\x1B[1;1H");

            println!();
            println!(
                "  {}  {}  {}",
                "WebPerf CLI".cyan().bold(),
                "v0.2.0".dimmed(),
                format!("WATCH MODE (every {}s, run #{})", interval_secs, run_count)
                    .yellow()
                    .bold()
            );
            println!("  {} {}", "Analyzing".white(), url.cyan().underline());
            if let Some(ref t) = cli.throttle {
                println!("  {} Throttle: {}", "⚡".yellow(), t);
            }
            println!("{}", "─".repeat(70).dimmed());

            let analysis = run_single_analysis(
                &url,
                timeout,
                &probe_filter,
                &regions,
                lighthouse,
                cli.flutter,
                cli.no_flutter,
                json_mode,
                &output_format,
                wcag_level,
            )
            .await;

            Renderer::print_summary(&analysis);

            // Save to history
            let probe_scores: Vec<history::ProbeScore> = analysis
                .probes
                .iter()
                .map(|p| history::ProbeScore {
                    name: p.probe_name.clone(),
                    score: renderer::probe_score_for_history(p),
                })
                .collect();
            let _ = history::save_to_history(
                &analysis.url,
                analysis.overall_score,
                &analysis.grade,
                probe_scores,
            );

            // Show trend from history
            if let Ok(entries) = history::load_history(&url) {
                if entries.len() >= 2 {
                    let latest = entries.last().map(|e| e.overall_score).unwrap_or(0.0);
                    let prev = entries[entries.len() - 2].overall_score;
                    let trend = if latest > prev + 2.0 {
                        "↑".green().bold()
                    } else if latest < prev - 2.0 {
                        "↓".red().bold()
                    } else {
                        "→".dimmed().bold()
                    };
                    println!(
                        "  {} Score trend: {:.0} {} {:.0} ({} runs tracked)",
                        "📊".to_string().dimmed(),
                        prev,
                        trend,
                        latest,
                        entries.len()
                    );
                }
            }

            println!(
                "\n  {} {}",
                "Next run in".dimmed(),
                format!("{}s (Ctrl+C to stop)", interval_secs).dimmed()
            );

            tokio::time::sleep(std::time::Duration::from_secs(interval_secs)).await;
        }
    } else {
        // Single page mode
        if !json_mode && output_format != "html" {
            println!();
            println!(
                "  {}  {}",
                "WebPerf CLI".cyan().bold(),
                "v0.2.0".dimmed()
            );
            println!("  {} {}", "Analyzing".white(), url.cyan().underline());
            if cli.warm {
                println!("  {} {}", "🔄".to_string(), "Warm/cached mode — measuring repeat-visit performance".yellow());
            }
            println!("{}", "─".repeat(70).dimmed());
        }

        let mut analysis = run_single_analysis(
            &url,
            timeout,
            &probe_filter,
            &regions,
            lighthouse,
            cli.flutter,
            cli.no_flutter,
            json_mode,
            &output_format,
            wcag_level,
        )
        .await;

        // AI-powered recommendations (opt-in with --ai) — run before output so JSON includes them
        if cli.ai {
            let tech_stack = rules_engine::detect_tech_stack(&analysis.probes);
            if !json_mode {
                println!(
                    "\n  {} {}",
                    "◉".cyan(),
                    "Fetching AI-powered recommendations...".dimmed()
                );
            }
            match ai_recs::get_ai_recommendations(
                &analysis,
                &tech_stack,
                &cli.ai_model,
                &cli.ai_detail,
            ).await {
                Ok(ai_recommendations) => {
                    analysis.ai_recommendations = Some(ai_recommendations);
                }
                Err(e) => {
                    eprintln!(
                        "  {} AI recommendations failed: {}",
                        "⚠".yellow(),
                        e
                    );
                }
            }
        }

        match output_format.as_str() {
            "json" => Renderer::print_json_summary(&analysis),
            "html" => {
                let html = html_report::generate_html_report(&analysis);
                if let Some(ref path) = cli.output {
                    if let Err(e) = std::fs::write(path, &html) {
                        eprintln!("{} Failed to write HTML report: {}", "Error:".red().bold(), e);
                    } else {
                        println!("  {} HTML report saved to {}", "✓".green(), path.cyan());
                    }
                } else {
                    println!("{}", html);
                }
            }
            _ => Renderer::print_summary(&analysis),
        }

        // Enhanced rule-based & AI recommendations (text mode only)
        if !json_mode && output_format != "html" {
            let tech_stack = rules_engine::detect_tech_stack(&analysis.probes);
            let enhanced_recs = rules_engine::generate_enhanced_recommendations(&analysis.probes, &tech_stack);
            if !enhanced_recs.is_empty() {
                rules_engine::print_enhanced_recommendations(&enhanced_recs);
            }

            // Print AI recs (already fetched above)
            if let Some(ref ai_recs) = analysis.ai_recommendations {
                ai_recs::print_ai_recommendations(ai_recs, false);
            }
        }

        // Save to history
        let probe_scores: Vec<history::ProbeScore> = analysis
            .probes
            .iter()
            .map(|p| history::ProbeScore {
                name: p.probe_name.clone(),
                score: renderer::probe_score_for_history(p),
            })
            .collect();
        let _ = history::save_to_history(
            &analysis.url,
            analysis.overall_score,
            &analysis.grade,
            probe_scores,
        );

        // Save JSON to file (for non-html formats)
        if output_format != "html" {
            if let Some(ref path) = cli.output {
                if let Ok(json) = serde_json::to_string_pretty(&analysis) {
                    if let Err(e) = std::fs::write(path, json) {
                        eprintln!("{} Failed to write output: {}", "Error:".red().bold(), e);
                    } else if !json_mode {
                        println!("  {} Saved to {}", "✓".green(), path.cyan());
                    }
                }
            }
        }

        // Budget check
        if let Some(budget) = budget {
            if analysis.overall_score < budget {
                eprintln!(
                    "{} Score {:.0} is below budget {:.0}",
                    "FAIL:".red().bold(),
                    analysis.overall_score,
                    budget
                );
                std::process::exit(1);
            }
        }
    }
}

/// Run a single-page analysis — shared by normal mode and watch mode
async fn run_single_analysis(
    url: &str,
    timeout: u64,
    probe_filter: &Option<Vec<String>>,
    regions: &Option<Vec<String>>,
    lighthouse: bool,
    force_flutter: bool,
    no_flutter: bool,
    json_mode: bool,
    output_format: &str,
    wcag_level: Option<probes::wcag::WcagLevel>,
) -> AnalysisResult {
    let mut orchestrator = Orchestrator::new(url.to_string(), timeout);

    // Add WCAG compliance probe if requested
    if let Some(level) = wcag_level {
        orchestrator.add_probe(Box::new(probes::wcag::WcagProbe::new(level)));
    }

    // Add geographic simulation probes if requested
    if let Some(ref region_list) = regions {
        for region_name in region_list {
            if let Some(profile) = probes::geo::find_region(region_name) {
                orchestrator.add_probe(Box::new(probes::geo::GeoProbe::new(profile.clone())));
            } else {
                eprintln!(
                    "{} Unknown region '{}'. Available: {}",
                    "Warning:".yellow().bold(),
                    region_name,
                    probes::geo::list_regions().join(", ")
                );
            }
        }
    }

    // Add Flutter Web probe: auto-detect unless --no-flutter, or force with --flutter
    if !no_flutter {
        let is_flutter = if force_flutter {
            true
        } else {
            if !json_mode && output_format != "html" {
                println!("  {} Detecting Flutter Web...", "◎".dimmed());
            }
            let detected = probes::flutter::detect_flutter(url).await;
            if detected && !json_mode && output_format != "html" {
                println!(
                    "  {} Flutter Web app detected — adding Flutter probe",
                    "✓".green()
                );
            }
            detected
        };
        if is_flutter {
            orchestrator.add_probe(Box::new(probes::flutter::FlutterProbe::new()));
        }
    }

    // Add Lighthouse correlation probe if requested
    if lighthouse {
        orchestrator.add_probe(Box::new(probes::lighthouse::LighthouseProbe::new()));
    }

    let results = if let Some(ref probe_names) = probe_filter {
        orchestrator.run_selected(probe_names, json_mode).await
    } else {
        orchestrator.run(json_mode).await
    };

    let (overall_score, grade) = calculate_overall_score(&results);
    let recommendations = collect_recommendations(&results);

    AnalysisResult {
        url: url.to_string(),
        timestamp: chrono::Utc::now().to_rfc3339(),
        probes: results,
        overall_score,
        grade,
        recommendations,
        ai_recommendations: None,
        waterfall: None,
        screenshots: screenshots::collect_screenshot_entries(),
    }
}
