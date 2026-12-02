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
    /// Check or format editable native specs as one batch.
    Fmt(SpecFmtArgs),
}

#[derive(Debug, clap::Args)]
pub struct SpecFmtArgs {
    /// Report differences without rewriting files.
    #[arg(long)]
    pub check: bool,
    /// Permit a rewrite to discard the listed XML comments.
    #[arg(long)]
    pub allow_comment_loss: bool,
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
    /// Paths relative to the project's specs root.
    #[arg(required = true, num_args = 1..)]
    pub paths: Vec<String>,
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
