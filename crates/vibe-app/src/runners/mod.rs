//! Receipt ledger (`<settings>/applications/runners.toml`) for installed wrapper
//! launchers (`PROP-059#launcher-runtime`).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

pub mod receipts;

pub use receipts::{
    RUNNERS_SCHEMA_VERSION, RunnerReceipt, RunnersLedger, StagedWrapper, commit_staged_locked,
    remove_key_locked,
};
