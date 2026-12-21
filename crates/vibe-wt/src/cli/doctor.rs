#![deny(unsafe_code)]
use clap::Args;

/// Filesystem and storage diagnostics; uses the global output and configuration options.
#[derive(Debug, Clone, Args)]
#[command(long_about = None)]
#[specmark::spec(
    documents = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct DoctorArgs {}
