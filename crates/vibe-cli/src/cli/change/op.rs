specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-PAYLOAD-AND-OPID");

use std::path::PathBuf;

#[derive(Debug, clap::Args)]
pub struct ChangeOpArgs {
    #[command(subcommand)]
    pub verb: ChangeOpVerb,
}

#[derive(Debug, clap::Args)]
pub struct ChangeOpCommon {
    #[command(flatten)]
    pub target_pair: crate::cli::TargetPairArgs,
    /// ID of the open change that will own this operation.
    #[arg(long)]
    pub change: String,
    #[arg(long)]
    pub op_id: Option<String>,
    /// Record the current target state on this operation only.
    #[arg(long)]
    pub pin: bool,
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
    /// Address: spec://<group>/<name>/common/<doc>[#<id>].
    #[arg(long)]
    pub target: String,
}

#[derive(Debug, clap::Args)]
pub struct BodyArgs {
    /// Plain paragraph text. For XML fact markup on add or replace, use --payload-file.
    #[arg(long, conflicts_with = "body_file")]
    pub body: Option<String>,
    #[arg(long)]
    pub body_file: Option<PathBuf>,
}

#[derive(Debug, clap::Args)]
pub struct UnitArgs {
    /// Unit kind, e.g. req, scenario, principle, prop, design or guide.
    #[arg(long)]
    pub kind: Option<String>,
    #[arg(long)]
    pub key: Option<String>,
    #[arg(long)]
    pub label: Vec<String>,
    #[command(flatten)]
    pub body: BodyArgs,
}

#[derive(Debug, clap::Subcommand)]
pub enum ChangeOpVerb {
    /// Stage creation of a native XML document; only fold writes the baseline.
    AddDoc {
        #[command(flatten)]
        common: ChangeOpCommon,
        #[arg(long)]
        title: String,
    },
    /// Discard a pending operation, not a baseline document or unit.
    Drop {
        #[command(flatten)]
        target_pair: crate::cli::TargetPairArgs,
        op_id: String,
        #[arg(long)]
        change: String,
        #[arg(long, default_value = ".")]
        path: PathBuf,
    },
    /// Add a new unit to a document or parent unit.
    Add {
        #[command(flatten)]
        common: ChangeOpCommon,
        /// Parent document or unit address; omit #root for an add-doc document.
        #[arg(long)]
        parent: String,
        /// New unit title (unless the XML payload supplies the unit).
        #[arg(long, required_unless_present = "payload_file")]
        title: Option<String>,
        /// XML spec containing the complete new unit, including any fact markup.
        #[arg(long, conflicts_with_all = ["title", "kind", "key", "label", "body", "body_file", "relates"])]
        payload_file: Option<PathBuf>,
        #[command(flatten)]
        fields: UnitArgs,
        #[arg(long)]
        relates: Vec<String>,
    },
    /// Replace only the wording of a unit.
    Retext {
        #[command(flatten)]
        common: ChangeOpCommon,
        #[command(flatten)]
        body: BodyArgs,
    },
    /// Replace a complete unit, optionally starting with its live subtree.
    Replace {
        #[command(flatten)]
        common: ChangeOpCommon,
        #[arg(long)]
        from_current: bool,
        #[arg(long)]
        title: Option<String>,
        #[command(flatten)]
        fields: UnitArgs,
        #[arg(long, conflicts_with_all = ["from_current", "title", "kind", "key", "label", "body", "body_file"])]
        payload_file: Option<PathBuf>,
    },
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
        /// Parent document or unit address; omit #root for an add-doc document.
        #[arg(long)]
        parent: String,
    },
}
