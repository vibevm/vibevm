//! Argument structs for the writing verbs of `vibe change`.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-SCAFFOLD");

use std::path::PathBuf;

/// Arguments of `vibe change close`.
#[derive(Debug, clap::Args)]
pub struct ChangeCloseArgs {
    #[command(flatten)]
    pub target_pair: crate::cli::TargetPairArgs,
    /// The change id.
    pub id: String,
    /// Project root; defaults to the current directory.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}

/// Fold arguments (also accepted by the `apply` alias).
/// ```no_run
/// let _ = std::process::Command::new("vibe").args(["change", "fold", "--help"]);
/// ```
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND")]
#[derive(Debug, clap::Args)]
pub struct ChangeFoldArgs {
    #[command(flatten)]
    pub target_pair: crate::cli::TargetPairArgs,
    /// The change id.
    pub id: String,
    /// Check every operation and print the plan; write nothing.
    #[arg(long)]
    pub plan_only: bool,
    /// Let an operation without a pin pass the freshness gate.
    #[arg(long)]
    pub allow_unpinned: bool,
    /// Project root; defaults to the current directory.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}

/// Arguments of `vibe change pin`.
#[derive(Debug, clap::Args)]
pub struct ChangePinArgs {
    #[command(flatten)]
    pub target_pair: crate::cli::TargetPairArgs,
    /// The change id.
    pub id: String,
    /// Rewrite every pin, not only the missing ones.
    #[arg(long)]
    pub refresh: bool,
    /// Project root; defaults to the current directory.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}

#[derive(Debug, clap::Args)]
pub struct ChangeNewArgs {
    #[command(flatten)]
    pub target_pair: crate::cli::TargetPairArgs,
    /// One installed spec:// fact address per flag. Omit for a local change (requires vibe >= 1.0.14).
    #[arg(long)]
    pub from: Vec<String>,
    /// The change title.
    #[arg(long)]
    pub title: String,
    /// Display slug; defaults to the title in lowercase with hyphens.
    #[arg(long)]
    pub slug: Option<String>,
    /// Immutable change id; defaults to a generated chg- id.
    #[arg(long)]
    pub id: Option<String>,
    /// Project root; defaults to the current directory.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}

#[derive(Debug, clap::Args)]
pub struct ChangeAskArgs {
    #[command(flatten)]
    pub target_pair: crate::cli::TargetPairArgs,
    /// The change id.
    pub id: String,
    /// The question text.
    pub text: String,
    /// One of this change's origin document addresses.
    #[arg(long)]
    pub about: Option<String>,
    /// Project root; defaults to the current directory.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}

#[derive(Debug, clap::Args)]
pub struct ChangeAnswerArgs {
    #[command(flatten)]
    pub target_pair: crate::cli::TargetPairArgs,
    /// The change id.
    pub id: String,
    /// The question id, for example q-1.
    pub question: String,
    /// The answer text.
    pub text: String,
    /// Project root; defaults to the current directory.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}

#[derive(Debug, clap::Args)]
pub struct ChangeQuestionsArgs {
    #[command(flatten)]
    pub target_pair: crate::cli::TargetPairArgs,
    /// The change id.
    pub id: String,
    /// Project root; defaults to the current directory.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}

#[derive(Debug, clap::Args)]
pub struct ChangeRebaseArgs {
    #[command(flatten)]
    pub target_pair: crate::cli::TargetPairArgs,
    /// The change id.
    pub id: String,
    /// Rewrite the origin captures to the installed packages.
    #[arg(long)]
    pub apply: bool,
    /// Project root; defaults to the current directory.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}

/// Compatibility name for fold arguments.
/// ```no_run
/// let _ = std::process::Command::new("vibe").args(["change", "apply", "--help"]);
/// ```
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND")]
pub type ChangeApplyArgs = ChangeFoldArgs;
