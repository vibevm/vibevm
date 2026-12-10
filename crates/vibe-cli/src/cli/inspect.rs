//! Argument structs for the project-inspection commands — `vibe show`
//! and `vibe check`.
//!
//! Split from the `cli` hub along command-family lines; the hub
//! re-exports everything, so `crate::cli::X` paths are unchanged.

specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#command-summary");

use std::path::PathBuf;

use clap::Subcommand;

#[derive(Debug, clap::Args)]
pub struct ShowArgs {
    #[command(subcommand)]
    pub command: ShowSubcommand,
}

#[derive(Debug, Subcommand)]
pub enum ShowSubcommand {
    /// Describe or evaluate an uninstalled ordinary package without effects.
    ConfigurationPreview(ShowConfigurationPreviewArgs),
    /// Version-two bounded public integer/profile preview; old bool route unchanged.
    ConfigurationPreviewV2(ShowConfigurationPreviewArgs),
    /// Read selected public package data from admitted retained configuration.
    ConfigurationData(ShowFeaturesArgs),
    /// Print the effective spec — every boot-lane file plus every
    /// installed package's `files_written`, concatenated with
    /// `spec://` provenance headers in stable order.
    Effective(ShowEffectiveArgs),

    /// Print the effective configuration with per-value provenance
    /// (default / vibe.toml / env-var).
    Config(ShowConfigArgs),

    /// Print every active feature recorded in the lockfile, grouped
    /// by package. Per PROP-003 §2.10 / `vibe show features`.
    Features(ShowFeaturesArgs),

    /// Print every active subskill recorded in the lockfile, grouped
    /// by package, with delivery mode and any `describes` PURL.
    Subskills(ShowSubskillsArgs),

    /// Print every PURL the project's lockfile binds to (the union of
    /// per-package `describes` declarations). Useful as a sanity
    /// check for upstream-version drift.
    Purls(ShowPurlsArgs),

    /// Print the canonical on-disk root of an installed package or one of
    /// its authenticated embedded sources.
    SourcePath(ShowSourcePathArgs),

    /// Print one spec section by its `spec://` address, from the version the lock selects.
    Section(ShowSectionArgs),
}

#[derive(Debug, clap::Args)]
pub struct ShowConfigurationPreviewArgs {
    /// Exact project requirement identity: group/name, never a source path.
    pub package: String,
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
    /// Bounded ordinary JSON answers only; no app envelope.
    #[arg(long, conflicts_with = "interactive")]
    pub input: Option<PathBuf>,
    /// Collect explicit answers in a terminal without installing anything.
    #[arg(long, conflicts_with_all = ["input", "json", "unattended"])]
    pub interactive: bool,
}

#[derive(Debug, clap::Args)]
pub struct ShowEffectiveArgs {
    /// Project root. Defaults to current directory.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}

#[derive(Debug, clap::Args)]
pub struct ShowConfigArgs {
    /// Project root. Defaults to current directory.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}

#[derive(Debug, clap::Args)]
pub struct ShowFeaturesArgs {
    /// Project root. Defaults to current directory.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}

#[derive(Debug, clap::Args)]
pub struct ShowSubskillsArgs {
    /// Project root. Defaults to current directory.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}

#[derive(Debug, clap::Args)]
pub struct ShowPurlsArgs {
    /// Project root. Defaults to current directory.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}

#[derive(Debug, clap::Args)]
pub struct ShowSourcePathArgs {
    /// Installed package reference. Qualified references are recommended;
    /// a short name is accepted only when it is unambiguous in the lockfile.
    pub package: String,

    /// Return this locked embedded source's verified cache tree instead of
    /// the package's normal `vibedeps` slot.
    #[arg(long)]
    pub embedded: Option<String>,

    /// Project root. Defaults to current directory.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}

#[derive(Debug, clap::Args)]
pub struct ShowSectionArgs {
    /// `spec://<group>/<name>[@<version>]/<document>[#anchor]`.
    pub address: String,
    /// Expand `#embed` directives in the section text.
    #[arg(long)]
    pub expand_embeds: bool,
    /// Project root. Defaults to current directory.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}

#[derive(Debug, clap::Args)]
pub struct TreeArgs {
    #[command(flatten)]
    pub launch: super::files::LaunchArgs,
    /// Tree report schema. Version 2 requires --json and cannot be used with --layers.
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=2))]
    pub schema_version: u8,

    /// Show project, personal and override trees as separate attributed layers.
    #[arg(long)]
    pub layers: bool,

    /// Project root. Defaults to the current directory.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,

    /// Force the plain ASCII tree instead of the interactive TUI — on a tty
    /// as well as off it (PROP-036 §2.11: `--plain` and a non-tty both render
    /// the static tree; neither enters interactive mode). Legal together with
    /// `-c`/`-t` and wins over both, so `--plain -t` prints the tree here
    /// rather than opening vibeterm.
    #[arg(long)]
    pub plain: bool,

    /// Open the in-terminal console TUI (today's default). Mutually exclusive
    /// with `-t` (TERMINAL-AIUI §6.2).
    #[arg(short = 'c', long, conflicts_with = "terminal")]
    pub console: bool,

    /// Open in the vibeterm desktop terminal instead of the current terminal.
    /// Mutually exclusive with `-c` (TERMINAL-AIUI §6.2).
    #[arg(short = 't', long, conflicts_with = "console")]
    pub terminal: bool,
}

#[derive(Debug, clap::Args)]
pub struct CheckArgs {
    #[command(flatten)]
    pub target_pair: crate::cli::TargetPairArgs,
    /// Check the personal specification project without initializing it.
    #[arg(short = 'g', long = "global", conflicts_with_all = ["path", "source_dir", "vibe_dir"])]
    pub global: bool,

    /// Project root with `vibe.toml`. Defaults to current directory.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,

    /// WAL is "stale" past this age. Default 24h matches the boot
    /// snippet's freshness rule.
    #[arg(long = "wal-max-age-hours", default_value_t = 24)]
    pub wal_max_age_hours: u64,

    /// REVIEW marker age threshold in days (`<!-- REVIEW: YYYY-MM-DD ... -->`).
    /// Default 14d per `VIBEVM-SPEC.md` §12.
    #[arg(long = "review-max-age-days", default_value_t = 14)]
    pub review_max_age_days: u64,
}
