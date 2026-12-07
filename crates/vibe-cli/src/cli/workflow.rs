//! Consumer workflow command line. The closed vocabularies are kernel wire types.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-CLI-SURFACE");
use clap::builder::{PossibleValuesParser, TypedValueParser};
use serde::de::DeserializeOwned;
use std::path::PathBuf;
use vibe_workflow::model::{AutoControlMode, ControlLevel, StorageKind, WorkflowTrack};

fn choices<T: DeserializeOwned + Clone + Send + Sync + 'static>(
    values: &'static [&'static str],
) -> impl TypedValueParser<Value = T> {
    PossibleValuesParser::new(values.iter().copied())
        .try_map(|s| serde_json::from_value(serde_json::Value::String(s)))
}
const STORAGE: &[&str] = &["private", "shared", "custom"];
#[derive(Debug, clap::Args)]
pub struct WorkflowArgs {
    /// Selected consumer root.
    #[arg(long, global = true, default_value = ".")]
    pub path: PathBuf,
    #[command(subcommand)]
    pub command: WorkflowVerb,
}
#[derive(Debug, clap::Subcommand)]
pub enum WorkflowVerb {
    /// Create a session or replay its creation.
    Start {
        #[arg(long, value_parser = choices::<WorkflowTrack>(&["bridge", "upgrade", "deslop", "import", "adopt"]))]
        track: WorkflowTrack,
        #[arg(long)]
        creation_key: String,
        /// Project-relative signed product selection for an import or adoption.
        #[arg(long)]
        request: Option<String>,
        #[arg(long, visible_alias="control", value_parser = choices::<ControlLevel>(&["strict", "yolo-arch-guard", "yolo"]))]
        control_level: Option<ControlLevel>,
        #[arg(long, default_value="private", value_parser = choices::<StorageKind>(STORAGE))]
        storage: StorageKind,
        #[arg(long)]
        destination: Option<PathBuf>,
    },
    /// List sessions recorded in this project without changing them.
    List {
        #[arg(long)]
        destination: Option<PathBuf>,
    },
    /// Read the committed session without advancing it.
    Status {
        #[arg(long)]
        session: String,
        #[arg(long)]
        destination: Option<PathBuf>,
    },
    /// Read, acknowledge or relay the outstanding instruction, or adopt an imported snapshot.
    Next {
        #[arg(long)]
        session: String,
        #[arg(long, requires_all=["issued_generation", "evidence"])]
        ack: Option<String>,
        #[arg(long, requires = "ack")]
        evidence: Option<PathBuf>,
        /// Structured headless verdict JSON object or `@path/to/file.json` (never accepted on `decide`).
        #[arg(long, requires = "ack")]
        verdict_input: Option<String>,
        #[arg(long)]
        issued_generation: Option<u64>,
        #[arg(long, conflicts_with_all=["ack", "evidence", "relay", "verdict_input"], requires_all=["issued_generation", "commit_digest"])]
        adopt_import: bool,
        #[arg(long, requires = "adopt_import")]
        commit_digest: Option<String>,
        #[arg(long)]
        relay: bool,
        #[arg(long)]
        destination: Option<PathBuf>,
    },
    /// Submit the owner's detached signature over an exact effect manifest.
    Decide {
        #[arg(long)]
        session: String,
        #[arg(long)]
        step: String,
        #[arg(long)]
        issued_generation: u64,
        #[arg(long)]
        actor: Option<String>,
        #[arg(long)]
        confirm_digest: Option<String>,
        #[arg(long)]
        proof: Option<PathBuf>,
        #[arg(long)]
        destination: Option<PathBuf>,
    },
    /// Relocate a committed session without changing its outstanding instruction.
    Move {
        #[arg(long)]
        session: String,
        #[arg(long, value_parser = choices::<StorageKind>(STORAGE))]
        to: StorageKind,
        #[arg(long)]
        step: String,
        #[arg(long)]
        issued_generation: u64,
        #[arg(long)]
        destination: Option<PathBuf>,
    },
    /// Inspect domain evidence without creating a session.
    Diagnose {
        /// Limit diagnosis to one project-relative domain (e.g. `.` or `sub/pkg`).
        #[arg(long)]
        domain: Option<String>,
        /// Include full domain evidence and import candidates.
        #[arg(long, conflicts_with = "compact")]
        include_import_preview: bool,
        /// Use the bounded summary even for machine output.
        #[arg(long)]
        compact: bool,
    },
    /// Observe the selected domain; enforce reviewed ceilings only when opted in.
    Slop {
        #[arg(long, value_parser = choices::<AutoControlMode>(&["advisory", "enforce-ratchet"]))]
        auto_control: Option<AutoControlMode>,
        #[arg(long)]
        baseline: Option<String>,
        #[arg(long)]
        scope: Option<String>,
    },
}
