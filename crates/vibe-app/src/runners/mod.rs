//! Runner receipt ledger (`<settings>/applications/runners.toml`), standalone
//! launcher inspection/creation, and bidirectional `binary <-> script`
//! conversion (`PROP-059#launcher-runtime`).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

pub mod convert;
pub mod receipts;
pub mod standalone;

pub use convert::{
    ConvertAction, ConvertOptions, ConvertReport, ConvertSurface, ConvertTarget, convert,
};
pub use receipts::{
    ExportedRunnerReceipt, RUNNERS_SCHEMA_VERSION, RunnerReceipt, RunnersLedger, StagedWrapper,
    commit_staged_locked, remove_key_locked,
};
pub use standalone::{CreatedLauncher, InspectedLauncher, create_standalone, inspect_path};
