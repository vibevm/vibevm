//! Command-line presentation for the daemon library.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
mod args;
mod commands;
mod render;
pub(super) use args::Args;
pub(super) use commands::run;
