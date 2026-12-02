//! Local cache inspection, cleanup and disaster recovery commands.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-CACHE");
use super::SpotPeerKindArg;
use clap::{Args, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Subcommand)]
pub enum SpotCacheCommand {
    /// Inspect local Spot snapshots without contacting Telegram.
    Inspect,
    /// Download and verify the current repository snapshot.
    Warm { repo: String },
    /// Remove selected local cache entries, never remote messages or installed packages.
    Prune(SpotCachePruneArgs),
}

#[derive(Debug, Args)]
pub struct SpotCachePruneArgs {
    /// Repository alias or cached repository ID. May be repeated.
    #[arg(long = "repo", conflicts_with = "all")]
    pub repos: Vec<String>,
    /// Exact group/name@version within the explicitly selected repositories.
    #[arg(long = "package", requires = "repos")]
    pub packages: Vec<String>,
    #[arg(long, conflicts_with = "peers_only")]
    pub thumbnails_only: bool,
    #[arg(long, conflicts_with = "packages")]
    pub peers_only: bool,
    /// Explicitly select all local repository buckets.
    #[arg(long)]
    pub all: bool,
    /// Approve the selected local cleanup (required without a terminal).
    #[arg(long)]
    pub yes: bool,
}

#[derive(Debug, Args)]
pub struct SpotRestoreArgs {
    /// Cached source alias or repository ID; no source account session is needed.
    pub source: String,
    #[arg(skip)]
    pub expected_source_generation: Option<u64>,
    #[arg(long)]
    pub alias: String,
    #[arg(long)]
    pub title: String,
    #[arg(long)]
    pub account: String,
    #[arg(long, conflicts_with_all=["plain", "export_access"])]
    pub raw: bool,
    #[arg(long, conflicts_with = "export_access")]
    pub plain: bool,
    #[arg(long, value_enum, default_value_t=SpotPeerKindArg::PrivateChannel)]
    pub kind: SpotPeerKindArg,
    #[arg(long)]
    pub handle: Option<String>,
    #[arg(long)]
    pub about: Option<String>,
    #[arg(long)]
    pub export_access: Option<PathBuf>,
    /// Skip missing archives only; corrupt archives always stop recovery.
    #[arg(long)]
    pub allow_partial: bool,
    #[arg(long, default_value_t=1500, value_parser=clap::value_parser!(u64).range(0..=60_000))]
    pub delay_min_ms: u64,
    #[arg(long, default_value_t=3500, value_parser=clap::value_parser!(u64).range(0..=60_000))]
    pub delay_max_ms: u64,
}
