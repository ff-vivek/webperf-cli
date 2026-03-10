pub mod accessibility;
pub mod browser;
pub mod coverage;
pub mod critical_path;
pub mod flutter;
pub mod geo;
pub mod lighthouse;
pub mod network;
pub mod resource;
pub mod seo;
pub mod server;
pub mod third_party;
pub mod waterfall;
pub mod wcag;

use crate::types::ProbeResult;
use anyhow::Result;
use async_trait::async_trait;

#[async_trait]
pub trait Probe: Send + Sync {
    fn name(&self) -> &str;
    fn category(&self) -> &str;
    fn timeout_secs(&self) -> u64 { 30 }
    async fn run(&self, url: &str) -> Result<ProbeResult>;
}

/// Build the default set of all probes
pub fn default_probes() -> Vec<Box<dyn Probe>> {
    vec![
        Box::new(network::NetworkProbe::new()),
        Box::new(resource::ResourceProbe::new()),
        Box::new(server::ServerProbe::new()),
        Box::new(critical_path::CriticalPathProbe::new()),
        Box::new(browser::BrowserProbe::new()),
        Box::new(waterfall::WaterfallProbe::new()),
        Box::new(coverage::CoverageProbe::new()),
        Box::new(third_party::ThirdPartyProbe::new()),
        Box::new(seo::SeoProbe::new()),
        Box::new(accessibility::AccessibilityProbe::new()),
    ]
}
