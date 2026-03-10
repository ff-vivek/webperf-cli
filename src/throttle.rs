use std::sync::OnceLock;

/// Global throttle profile applied to all CDP-based probes
static THROTTLE: OnceLock<Option<ThrottleProfile>> = OnceLock::new();

#[derive(Debug, Clone)]
pub struct ThrottleProfile {
    pub name: &'static str,
    pub download_throughput: f64, // bytes per second
    pub upload_throughput: f64,   // bytes per second
    pub latency: f64,             // ms
    pub cpu_slowdown: f64,        // multiplier (1.0 = no throttle)
}

/// Preset throttle profiles
pub fn get_profile(name: &str) -> Option<ThrottleProfile> {
    match name.to_lowercase().as_str() {
        "slow3g" | "slow-3g" => Some(ThrottleProfile {
            name: "Slow 3G",
            download_throughput: 500.0 * 1024.0 / 8.0, // 500 Kbps
            upload_throughput: 500.0 * 1024.0 / 8.0,
            latency: 400.0,
            cpu_slowdown: 4.0,
        }),
        "fast3g" | "fast-3g" | "3g" => Some(ThrottleProfile {
            name: "Fast 3G",
            download_throughput: 1.6 * 1024.0 * 1024.0 / 8.0, // 1.6 Mbps
            upload_throughput: 750.0 * 1024.0 / 8.0,
            latency: 150.0,
            cpu_slowdown: 4.0,
        }),
        "4g" | "lte" => Some(ThrottleProfile {
            name: "4G LTE",
            download_throughput: 4.0 * 1024.0 * 1024.0 / 8.0, // 4 Mbps
            upload_throughput: 3.0 * 1024.0 * 1024.0 / 8.0,
            latency: 20.0,
            cpu_slowdown: 1.0,
        }),
        "cable" | "broadband" => Some(ThrottleProfile {
            name: "Cable",
            download_throughput: 5.0 * 1024.0 * 1024.0 / 8.0, // 5 Mbps
            upload_throughput: 1.0 * 1024.0 * 1024.0 / 8.0,
            latency: 14.0,
            cpu_slowdown: 1.0,
        }),
        _ => None,
    }
}

/// List available throttle profile names
pub fn available_profiles() -> &'static [&'static str] {
    &["slow3g", "fast3g", "4g", "cable"]
}

/// Set the global throttle profile (call once from main)
pub fn set_global(profile: Option<ThrottleProfile>) {
    let _ = THROTTLE.set(profile);
}

/// Get the current global throttle profile
pub fn get_global() -> Option<&'static ThrottleProfile> {
    THROTTLE.get().and_then(|p| p.as_ref())
}
