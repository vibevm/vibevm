//! Explicit project and source checkout for commands which also accept a stealth binding.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES");
use std::path::PathBuf;

#[derive(Debug, Clone, Default, clap::Args)]
pub struct TargetPairArgs {
    /// Vibe project directory, independent of the source checkout.
    #[arg(long)]
    pub vibe_dir: Option<PathBuf>,
    /// Source checkout to inspect or edit (defaults to the selected path).
    #[arg(long)]
    pub source_dir: Option<PathBuf>,
}
