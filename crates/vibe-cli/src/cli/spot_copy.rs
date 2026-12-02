//! Copy verified coordinates to a writable Spot repository.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#UI-PACKAGE");
use clap::Args;

#[derive(Debug, Args)]
pub struct SpotCopyArgs {
    /// Source Spot/Local repository alias or package directory.
    pub source: String,
    /// Destination Spot repository alias.
    pub target: String,
    /// Exact group/name@version coordinates to copy.
    #[arg(required = true, num_args = 1..)]
    pub coordinates: Vec<String>,
    /// Replace conflicting target versions.
    #[arg(long)]
    pub replace: bool,
    /// Delete verified superseded posts only after indexing the replacement.
    #[arg(long, requires = "replace")]
    pub delete_old: bool,
    /// Publish a fresh destination META post.
    #[arg(long)]
    pub new_meta: bool,
    /// Minimum inter-package pause in milliseconds.
    #[arg(long, default_value_t=1500, value_parser=clap::value_parser!(u64).range(0..=60_000))]
    pub delay_min_ms: u64,
    /// Maximum inter-package pause in milliseconds before adaptive backoff.
    #[arg(long, default_value_t=3500, value_parser=clap::value_parser!(u64).range(0..=60_000))]
    pub delay_max_ms: u64,
}
