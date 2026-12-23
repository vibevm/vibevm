#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A07-catalog-and-launch#options"
);
use vibe_agents::{
    catalog::{options::Catalog, preflight::Search},
    launch_seam::LocalProcessExecutor,
};
pub fn run() -> anyhow::Result<serde_json::Value> {
    let rows = Search::local().inventory(&LocalProcessExecutor, &std::env::current_dir()?);
    let entries = rows
        .iter()
        .map(|row| serde_json::json!({"check":row,"options":Catalog::new(row,Default::default())}))
        .collect::<Vec<_>>();
    Ok(serde_json::json!({"agents":entries}))
}
