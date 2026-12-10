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
    /// Compose a base Markdown document with one or more overlay layers.
    Compose(SpecComposeArgs),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum SpecComposeStrategyArg {
    Replace,
    Prepend,
    Append,
    Wrap,
    #[value(name = "replace-section")]
    ReplaceSection,
}

#[derive(Debug, clap::Args)]
pub struct SpecComposeArgs {
    /// Base Markdown file to compose onto.
    #[arg(long, value_name = "PATH")]
    pub base: PathBuf,
    /// Overlay/patch Markdown file (repeatable; applied in order).
    #[arg(
        long = "layer",
        value_name = "PATH",
        required = true,
        action = clap::ArgAction::Append
    )]
    pub layers: Vec<PathBuf>,
    /// Composition strategy applied to the layer(s).
    #[arg(long, value_enum)]
    pub strategy: SpecComposeStrategyArg,
    /// ATX heading text or slug (required when --strategy replace-section).
    #[arg(long, value_name = "TEXT")]
    pub selector: Option<String>,
    /// Wrapper placeholder token (used when --strategy wrap).
    #[arg(long, value_name = "TEXT", default_value = "{{body}}")]
    pub placeholder: String,
    /// Write composed Markdown atomically to this path instead of stdout.
    #[arg(long, value_name = "PATH")]
    pub output: Option<PathBuf>,
    /// Compute and report the composition plan without writing --output.
    #[arg(long)]
    pub plan_only: bool,
}

#[derive(Debug, clap::Args)]
pub struct SpecFmtArgs {
    #[command(flatten)]
    pub target_pair: crate::cli::TargetPairArgs,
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
    #[command(flatten)]
    pub target_pair: crate::cli::TargetPairArgs,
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
