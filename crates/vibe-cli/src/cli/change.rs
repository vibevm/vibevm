specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-COMMANDS");

mod op;
pub use op::*;
mod write;
pub use write::*;

use std::path::PathBuf;

#[derive(Debug, clap::Args)]
pub struct ChangeArgs {
    #[command(subcommand)]
    pub command: ChangeSubcommand,
}

#[derive(Debug, clap::Subcommand)]
pub enum ChangeSubcommand {
    /// Create a local change or capture installed origin fact addresses.
    New(ChangeNewArgs),
    /// Append an operation to a native change.
    Op(ChangeOpArgs),
    /// Write the current unit digests into the pins of a change's delta.
    Pin(ChangePinArgs),
    /// Fold a change into its documents; --plan-only prints the plan and writes nothing.
    Apply(ChangeApplyArgs),
    /// Record that every operation of a change is applied: write closure.toml.
    Close(ChangeCloseArgs),
    /// Compare origin captures with the installed packages; --apply moves them.
    Rebase(ChangeRebaseArgs),
    /// Record a question in a change.
    Ask(ChangeAskArgs),
    /// Answer a question as a normative refinement document.
    Answer(ChangeAnswerArgs),
    /// List a change's questions and their state.
    Questions(ChangeQuestionsArgs),
    /// List the authored changes under the selected node's spec root.
    List(ChangeListArgs),
    /// Show one authored change: digests, documents, work items and origin drift.
    Show(ChangeShowArgs),
    /// Check authored changes against the installed project; exit 1 on a refusal or a stale or missing origin capture.
    Check(ChangeCheckArgs),
}

#[derive(Debug, clap::Args)]
pub struct ChangeListArgs {
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}

#[derive(Debug, clap::Args)]
pub struct ChangeShowArgs {
    pub id: String,
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}

#[derive(Debug, clap::Args)]
pub struct ChangeCheckArgs {
    pub id: Option<String>,
    /// Additional changes to check against the working tree.
    pub ids: Vec<String>,
    /// Check exactly one native change against this local Git revision.
    #[arg(long, value_name = "GIT-REF", requires = "id", conflicts_with = "ids")]
    pub against: Option<String>,
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}
