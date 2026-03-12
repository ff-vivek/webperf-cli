use crate::probes::{self, Probe};
use crate::renderer::Renderer;
use crate::types::ProbeResult;
use crate::warm;
use std::sync::Arc;
use tokio::sync::mpsc;

pub enum ProbeEvent {
    Started(String),
    WarmingUp(String),
    Completed(ProbeResult),
    Failed(String, String),
    AllDone,
}

pub struct Orchestrator {
    url: String,
    timeout: u64,
    extra_probes: Vec<Box<dyn Probe>>,
}

impl Orchestrator {
    pub fn new(url: String, timeout: u64) -> Self {
        Self { url, timeout, extra_probes: Vec::new() }
    }

    pub fn add_probe(&mut self, probe: Box<dyn Probe>) {
        self.extra_probes.push(probe);
    }

    pub async fn run(&mut self, json_mode: bool) -> Vec<ProbeResult> {
        let mut all_probes = probes::default_probes();
        all_probes.append(&mut self.extra_probes);
        self.run_probes(all_probes, json_mode).await
    }

    pub async fn run_selected(&mut self, probe_names: &[String], json_mode: bool) -> Vec<ProbeResult> {
        let mut all_probes = probes::default_probes();
        all_probes.append(&mut self.extra_probes);
        let selected: Vec<Box<dyn Probe>> = all_probes
            .into_iter()
            .filter(|p| {
                let name_lower = p.name().to_lowercase();
                probe_names.iter().any(|n| name_lower.contains(&n.to_lowercase()))
            })
            .collect();

        if selected.is_empty() {
            eprintln!("No matching probes found. Available probes:");
            for p in probes::default_probes() {
                eprintln!("  - {}", p.name());
            }
            return Vec::new();
        }

        self.run_probes(selected, json_mode).await
    }

    async fn run_probes(&self, probes: Vec<Box<dyn Probe>>, json_mode: bool) -> Vec<ProbeResult> {
        let (tx, rx) = mpsc::channel::<ProbeEvent>(32);
        let renderer = Arc::new(Renderer::new(json_mode));

        // Set up warm-up progress relay: warm::notify_warming() -> WarmingUp event
        if warm::is_enabled() {
            let (warm_tx, mut warm_rx) = mpsc::channel::<String>(16);
            warm::set_progress_tx(warm_tx);
            let event_tx = tx.clone();
            tokio::spawn(async move {
                while let Some(name) = warm_rx.recv().await {
                    let _ = event_tx.send(ProbeEvent::WarmingUp(name)).await;
                }
            });
        }

        let render_handle = {
            let renderer = renderer.clone();
            tokio::spawn(async move {
                renderer.listen(rx).await;
            })
        };

        let mut handles = Vec::new();

        for probe in probes {
            let tx = tx.clone();
            let url = self.url.clone();
            let base_timeout = self.timeout.max(probe.timeout_secs());
            // Warm mode needs extra time for the cache-warming first load
            let timeout = if warm::is_enabled() { base_timeout + 30 } else { base_timeout };

            handles.push(tokio::spawn(async move {
                let name = probe.name().to_string();
                let _ = tx.send(ProbeEvent::Started(name.clone())).await;

                match tokio::time::timeout(
                    std::time::Duration::from_secs(timeout),
                    probe.run(&url),
                ).await {
                    Ok(Ok(result)) => {
                        let _ = tx.send(ProbeEvent::Completed(result.clone())).await;
                        Some(result)
                    }
                    Ok(Err(e)) => {
                        let _ = tx.send(ProbeEvent::Failed(name, e.to_string())).await;
                        None
                    }
                    Err(_) => {
                        let _ = tx.send(ProbeEvent::Failed(name, "Timeout".to_string())).await;
                        None
                    }
                }
            }));
        }

        let mut results = Vec::new();
        for handle in handles {
            if let Ok(Some(result)) = handle.await {
                results.push(result);
            }
        }

        let _ = tx.send(ProbeEvent::AllDone).await;
        drop(tx);
        let _ = render_handle.await;

        results
    }
}
