specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-PAYLOAD-AND-OPID");

use std::path::PathBuf;

#[derive(Debug, clap::Args)]
pub struct ChangeOpArgs {
    #[command(subcommand)]
    pub verb: ChangeOpVerb,
}

#[derive(Debug, clap::Args)]
pub struct ChangeOpCommon {
    #[arg(long)]
    pub change: String,
    #[arg(long)]
    pub op_id: Option<String>,
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
    #[arg(long)]
    pub target: String,
}

#[derive(Debug, clap::Subcommand)]
pub enum ChangeOpVerb {
    /// Remove a unit, optionally naming its successor.
    Remove {
        #[command(flatten)]
        common: ChangeOpCommon,
        #[arg(long)]
        reason: Option<String>,
        #[arg(long)]
        heir: Option<String>,
    },
    /// Rename the key of a unit without changing its title.
    Rename {
        #[command(flatten)]
        common: ChangeOpCommon,
        #[arg(long)]
        to_key: String,
    },
    /// Move a unit under another parent in its document.
    Move {
        #[command(flatten)]
        common: ChangeOpCommon,
        #[arg(long)]
        parent: String,
    },
}
