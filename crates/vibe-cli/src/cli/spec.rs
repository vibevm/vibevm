specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-NEW-COMMAND");

use std::path::PathBuf;

#[derive(Debug, clap::Args)]
pub struct SpecArgs {
    #[command(subcommand)]
    pub command: SpecSubcommand,
}

#[derive(Debug, clap::Subcommand)]
pub enum SpecSubcommand {
    /// Create an addressable document without replacing any existing spec.
    New(SpecNewArgs),
}

#[derive(Debug, Default, clap::Args)]
pub struct SpecNewArgs {
    /// Document path relative to the project's specs root.
    pub relative_path: String,
    #[arg(long)]
    pub title: String,
    #[arg(long)]
    pub format: Option<String>,
    #[arg(long)]
    pub kind: Option<String>,
    #[arg(long)]
    pub id: Option<String>,
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}
