//! Argument structs for the writing verbs of `vibe change`.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-SCAFFOLD");

use std::path::PathBuf;

/// Arguments of `vibe change close`.
#[derive(Debug, clap::Args)]
pub struct ChangeCloseArgs {
    /// The change id.
    pub id: String,
    /// Project root; defaults to the current directory.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}

/// Arguments of `vibe change apply`.
#[derive(Debug, clap::Args)]
pub struct ChangeApplyArgs {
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
    /// The change id.
    pub id: String,
    /// Project root; defaults to the current directory.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}

#[derive(Debug, clap::Args)]
pub struct ChangeRebaseArgs {
    /// The change id.
    pub id: String,
    /// Rewrite the origin captures to the installed packages.
    #[arg(long)]
    pub apply: bool,
    /// Project root; defaults to the current directory.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}
