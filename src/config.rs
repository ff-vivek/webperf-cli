use serde::Deserialize;
use std::collections::HashMap;
use std::path::PathBuf;

/// Top-level configuration from webperf.toml
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct Config {
    /// Default timeout per probe in seconds
    pub timeout: Option<u64>,
    /// Default probes to run (if not specified via CLI)
    pub probes: Option<Vec<String>>,
    /// Score budget for CI gating
    pub budget: Option<f64>,
    /// Output format: "text", "json", "html"
    pub format: Option<String>,
    /// Geographic regions to simulate by default
    pub regions: Option<Vec<String>>,
    /// Enable Lighthouse correlation by default
    pub lighthouse: Option<bool>,
    /// Device profile presets
    pub device: Option<DeviceConfig>,
    /// Custom threshold overrides keyed by metric name
    pub thresholds: Option<HashMap<String, ThresholdOverride>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DeviceConfig {
    pub name: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub user_agent: Option<String>,
    pub dpr: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ThresholdOverride {
    pub good: Option<f64>,
    pub poor: Option<f64>,
}

impl Config {
    /// Load config from the first file found:
    /// 1. ./webperf.toml
    /// 2. ~/.config/webperf/config.toml
    pub fn load() -> Self {
        let candidates = vec![
            PathBuf::from("webperf.toml"),
            dirs::config_dir()
                .map(|d| d.join("webperf").join("config.toml"))
                .unwrap_or_default(),
        ];

        for path in candidates {
            if path.exists() {
                if let Ok(content) = std::fs::read_to_string(&path) {
                    match toml::from_str::<Config>(&content) {
                        Ok(config) => return config,
                        Err(e) => {
                            eprintln!("Warning: Failed to parse {}: {}", path.display(), e);
                        }
                    }
                }
            }
        }

        Config::default()
    }
}
