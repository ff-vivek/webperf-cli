use std::sync::OnceLock;
use tokio::sync::mpsc;
use std::sync::Mutex;

/// Global warm/cached mode flag.
/// When enabled, browser-based probes load the page twice in the same
/// session — the first load populates the browser cache, the second
/// (measured) load simulates a repeat visit.
static WARM: OnceLock<bool> = OnceLock::new();

/// Global sender for warm-up status notifications.
static WARM_TX: OnceLock<Mutex<Option<mpsc::Sender<String>>>> = OnceLock::new();

/// Set the global warm mode (call once from main).
pub fn set_global(enabled: bool) {
    let _ = WARM.set(enabled);
}

/// Returns true if warm (cached) mode is active.
pub fn is_enabled() -> bool {
    WARM.get().copied().unwrap_or(false)
}

/// Register a sender for warm-up progress notifications.
pub fn set_progress_tx(tx: mpsc::Sender<String>) {
    let _ = WARM_TX.set(Mutex::new(Some(tx)));
}

/// Notify that a probe is warming up (non-blocking, best-effort).
pub fn notify_warming(probe_name: &str) {
    if let Some(mutex) = WARM_TX.get() {
        if let Ok(guard) = mutex.lock() {
            if let Some(tx) = guard.as_ref() {
                let _ = tx.try_send(probe_name.to_string());
            }
        }
    }
}
