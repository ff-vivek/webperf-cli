//! Screenshot capture at key page lifecycle moments.
//!
//! When `--screenshots <dir>` is enabled, captures PNG screenshots at:
//!   1. Initial load (after DOMContentLoaded)
//!   2. First Contentful Paint detected
//!   3. Each stability check (filmstrip)
//!   4. Canvas detected (Flutter apps)
//!   5. App stabilized (final state)
//!
//! Generates a filmstrip summary and an HTML contact sheet.

use chromiumoxide::page::{Page, ScreenshotParams};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Instant;

/// Global screenshots output directory. None = disabled.
static SCREENSHOT_DIR: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Enable screenshots and set the output directory (call once from main)
pub fn set_dir(dir: Option<PathBuf>) {
    let _ = SCREENSHOT_DIR.set(dir);
}

/// Check if screenshots are enabled
pub fn is_enabled() -> bool {
    SCREENSHOT_DIR
        .get()
        .and_then(|d| d.as_ref())
        .is_some()
}

/// Get the output directory (if enabled)
fn get_dir() -> Option<&'static PathBuf> {
    SCREENSHOT_DIR.get().and_then(|d| d.as_ref())
}

/// A captured screenshot with metadata
#[derive(Debug, Clone)]
pub struct CapturedScreenshot {
    pub path: PathBuf,
    pub label: String,
    pub elapsed_ms: u64,
}

/// Take a screenshot at a labeled lifecycle moment.
/// Returns the file path if successful, None if screenshots are disabled or it fails.
pub async fn capture(
    page: &Page,
    label: &str,
    probe_name: &str,
    start: &Instant,
) -> Option<CapturedScreenshot> {
    let dir = get_dir()?;

    let elapsed_ms = start.elapsed().as_millis() as u64;
    // Sanitize label for filename
    let safe_label = label
        .to_lowercase()
        .replace(' ', "-")
        .replace(|c: char| !c.is_alphanumeric() && c != '-', "");
    let safe_probe = probe_name
        .to_lowercase()
        .replace(' ', "-")
        .replace(|c: char| !c.is_alphanumeric() && c != '-', "");

    let filename = format!(
        "{:05}ms-{}-{}.png",
        elapsed_ms, safe_probe, safe_label
    );
    let path = dir.join(&filename);

    match page
        .save_screenshot(ScreenshotParams::builder().build(), &path)
        .await
    {
        Ok(_) => Some(CapturedScreenshot {
            path,
            label: label.to_string(),
            elapsed_ms,
        }),
        Err(_) => None,
    }
}

/// Scan the screenshot directory and return metadata for all captured PNGs.
pub fn collect_screenshot_entries() -> Option<Vec<crate::types::ScreenshotEntry>> {
    let dir = get_dir()?;
    let mut entries = Vec::new();
    if let Ok(read_dir) = std::fs::read_dir(dir) {
        for entry in read_dir.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("png") {
                let filename = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
                // Parse "00123ms-probe-label" format
                let parts: Vec<&str> = filename.splitn(3, '-').collect();
                let elapsed_ms = parts.first()
                    .and_then(|p| p.strip_suffix("ms"))
                    .and_then(|p| p.parse::<u64>().ok())
                    .unwrap_or(0);
                let label = if parts.len() >= 3 { parts[2].to_string() } else { filename.clone() };
                entries.push(crate::types::ScreenshotEntry {
                    path: path.to_string_lossy().to_string(),
                    label,
                    elapsed_ms,
                });
            }
        }
    }
    entries.sort_by_key(|e| e.elapsed_ms);
    if entries.is_empty() { None } else { Some(entries) }
}

/// Generate an HTML contact sheet from all captured screenshots.
/// Saved as `filmstrip.html` in the screenshots directory.
pub fn generate_filmstrip(screenshots: &[CapturedScreenshot], url: &str) -> Option<PathBuf> {
    let dir = get_dir()?;
    if screenshots.is_empty() {
        return None;
    }

    let mut html = format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>WebPerf Filmstrip — {url}</title>
<style>
  body {{ background: #1a1a2e; color: #eee; font-family: system-ui, sans-serif; padding: 20px; }}
  h1 {{ color: #00d4ff; font-size: 1.4em; }}
  .filmstrip {{ display: flex; gap: 16px; overflow-x: auto; padding: 16px 0; }}
  .frame {{
    flex-shrink: 0; text-align: center; background: #16213e; border-radius: 8px;
    padding: 12px; border: 1px solid #0f3460;
  }}
  .frame img {{ width: 320px; height: 180px; object-fit: contain; border-radius: 4px; }}
  .frame .time {{ color: #00d4ff; font-weight: bold; font-size: 1.1em; margin-top: 8px; }}
  .frame .label {{ color: #aaa; font-size: 0.85em; margin-top: 4px; }}
  .timeline {{
    display: flex; align-items: center; margin: 20px 0; padding: 0 16px;
    position: relative; height: 40px;
  }}
  .timeline .bar {{ flex: 1; height: 4px; background: #0f3460; border-radius: 2px; position: relative; }}
  .timeline .dot {{
    width: 12px; height: 12px; background: #00d4ff; border-radius: 50%;
    position: absolute; top: -4px; transform: translateX(-50%);
  }}
  .timeline .dot-label {{
    position: absolute; top: 16px; transform: translateX(-50%);
    font-size: 0.7em; color: #aaa; white-space: nowrap;
  }}
</style>
</head>
<body>
<h1>WebPerf Filmstrip — {url}</h1>
"#
    );

    // Timeline bar
    let max_time = screenshots.iter().map(|s| s.elapsed_ms).max().unwrap_or(1).max(1);
    html.push_str("<div class=\"timeline\"><div class=\"bar\">");
    for s in screenshots {
        let pct = (s.elapsed_ms as f64 / max_time as f64) * 100.0;
        html.push_str(&format!(
            "<div class=\"dot\" style=\"left:{pct:.1}%\"><div class=\"dot-label\">{}ms<br>{}</div></div>",
            s.elapsed_ms, s.label
        ));
    }
    html.push_str("</div></div>\n");

    // Filmstrip frames
    html.push_str("<div class=\"filmstrip\">\n");
    for s in screenshots {
        let filename = s.path.file_name().unwrap_or_default().to_string_lossy();
        html.push_str(&format!(
            "<div class=\"frame\"><img src=\"{filename}\" alt=\"{}\"><div class=\"time\">{}ms</div><div class=\"label\">{}</div></div>\n",
            s.label, s.elapsed_ms, s.label
        ));
    }
    html.push_str("</div>\n</body></html>");

    let filmstrip_path = dir.join("filmstrip.html");
    if std::fs::write(&filmstrip_path, html).is_ok() {
        Some(filmstrip_path)
    } else {
        None
    }
}
