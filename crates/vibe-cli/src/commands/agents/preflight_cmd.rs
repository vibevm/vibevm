#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A07-catalog-and-launch#preflight"
);
use std::{sync::LazyLock, time::Instant};
use vibe_agents::{
    catalog::preflight::{Cache, Search},
    launch_seam::LocalProcessExecutor,
};
#[derive(Debug, clap::Args)]
pub struct Options {
    #[arg(long)]
    pub refresh: bool,
}
pub fn run(options: Options) -> anyhow::Result<serde_json::Value> {
    static CACHE: LazyLock<Cache> = LazyLock::new(Cache::default);
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    let (inventory, _) = CACHE
        .refresh(
            &LocalProcessExecutor,
            "local",
            &std::env::current_dir()?,
            &Search::local(),
            START.elapsed().as_millis() as u64,
            options.refresh,
        )
        .map_err(anyhow::Error::msg)?;
    Ok(serde_json::to_value(inventory)?)
}
