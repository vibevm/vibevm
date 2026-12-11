specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#VIBEPKG-PORTABLE-ARCHIVE");

use clap::{Args, Subcommand};
use std::path::PathBuf;
#[derive(Debug, Args)]
pub struct PkgArgs {
    #[command(subcommand)]
    pub command: PkgCommand,
}
#[derive(Debug, Subcommand)]
pub enum PkgCommand {
    /// Pack a package directory into a verified .vibepkg archive.
    Pack {
        dir: PathBuf,
        #[arg(long)]
        output: Option<PathBuf>,
        #[arg(long)]
        force: bool,
    },
}
#[derive(Debug, Args)]
pub struct SpotExportPackageArgs {
    pub repo: String,
    #[arg(long)]
    pub group: String,
    #[arg(long)]
    pub name: String,
    #[arg(long, default_value = "1.0.0")]
    pub version: semver::Version,
    #[arg(long)]
    pub description: Option<String>,
    #[arg(long)]
    pub output: Option<PathBuf>,
    #[arg(long)]
    pub force: bool,
}
