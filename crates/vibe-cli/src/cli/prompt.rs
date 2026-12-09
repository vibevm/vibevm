//! Grammar for `vibe prompt`: the explicit operations surface of the
//! cache-stable system-prompt prefix (PROP-076 `#SYS-OPERATIONS-SURFACE`,
//! `#SYS-OPERATIONS-PATH-AND-FLAGS`).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-076#SYS-OPERATIONS-SURFACE");

use std::path::PathBuf;

/// Arguments for `vibe prompt`.
#[derive(Debug, clap::Args)]
pub struct PromptArgs {
    #[command(subcommand)]
    pub command: PromptCommand,
}

/// Which artifact `vibe prompt path` is asked about. There are two because
/// there are two artifacts: the lane is what a launch delivery points at,
/// and the system prefix is what an API caller sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum PromptPart {
    /// `vibevm/vibespecs/boot/AGENT-LANE.md`.
    Lane,
    /// `vibevm/vibespecs/boot/SYSTEM.md`.
    System,
}

#[derive(Debug, clap::Subcommand)]
pub enum PromptCommand {
    #[command(hide = true)]
    AgyHook {
        #[arg(long)]
        lane: PathBuf,
    },
    /// Opt this project in to the system prompt: write a minimal authored
    /// SYSTEM-TEMPLATE.md naming the project. Builds nothing.
    Init {
        /// The node, as a workspace-relative path. Default: the selected one.
        #[arg(long, value_name = "REL")]
        node: Option<String>,
        /// The project directory to work in.
        #[arg(long, default_value = ".")]
        path: PathBuf,
    },

    /// Explicitly write a private composed prefix; never sends an API request.
    Compose {
        #[arg(long, value_name = "REL")]
        node: Option<String>,
        #[arg(long, default_value = ".")]
        path: PathBuf,
        #[arg(long, value_name = "os=<name>")]
        session_target: Option<String>,
    },

    /// Regenerate the node's prefix, sidecar and agent lane explicitly,
    /// through the one boot transaction. Ends with one summary line naming
    /// what happened and where.
    Build {
        /// The node, as a workspace-relative path. Default: the selected one.
        #[arg(long, value_name = "REL")]
        node: Option<String>,
        /// The project directory to work in.
        #[arg(long, default_value = ".")]
        path: PathBuf,
    },

    /// Compare the current inputs with the published artifacts, read-only.
    /// Writes nothing, opens no connection and invokes no compile provider.
    Check {
        #[arg(long, value_name = "REL")]
        node: Option<String>,
        #[arg(long, default_value = ".")]
        path: PathBuf,
        /// A model context window in bytes, against which the lane's size
        /// is reported. Absent reports the size and no verdict about it.
        #[arg(long, value_name = "BYTES")]
        model_window: Option<usize>,
    },

    /// Return one request's materials — bands P, U and G separately, with
    /// their observed digests and the recommended cache breakpoints. Never a
    /// ready-to-send request, and never a rebuild.
    Prepare {
        #[arg(long, value_name = "REL")]
        node: Option<String>,
        #[arg(long, default_value = ".")]
        path: PathBuf,
        /// The session's operating system, as `os=<name>`. A gated row is
        /// decided only against an explicitly supplied target; the
        /// generator's own operating system is never used.
        #[arg(long, value_name = "os=<name>")]
        session_target: Option<String>,
    },

    /// Build the request envelope an API runner sends: which band sits in
    /// which API role, in what order, with the tool block's position and
    /// the recommended cache boundaries. A document, never a request —
    /// nothing here contacts a provider.
    Capture {
        #[arg(long, value_name = "REL")]
        node: Option<String>,
        #[arg(long, default_value = ".")]
        path: PathBuf,
        /// The session's operating system, as `os=<name>`, for band G.
        #[arg(long, value_name = "os=<name>")]
        session_target: Option<String>,
        /// Band T — the caller's own task content. vibe never invents one:
        /// absent, the envelope declares the slot and carries no message.
        #[arg(long, value_name = "TEXT")]
        task: Option<String>,
        /// Include each block's bytes. Off by default, because the
        /// envelope's structure is the answer most callers want and the
        /// prefix alone is hundreds of kilobytes.
        #[arg(long)]
        with_text: bool,
        /// A provider response already saved to disk, whose own usage
        /// record is read back as cache diagnostics. Read from a file:
        /// this command contacts no provider.
        #[arg(long, value_name = "FILE")]
        usage: Option<PathBuf>,
    },

    /// Print the absolute path of a generated artifact, with its size, hash
    /// and freshness. A stale or missing artifact is reported as stale or
    /// missing with the build that fixes it, never as an empty path.
    Path {
        /// Which artifact. Default: the lane.
        #[arg(long, value_enum, default_value = "lane")]
        part: PromptPart,
        #[arg(long, value_name = "REL")]
        node: Option<String>,
        #[arg(long, default_value = ".")]
        path: PathBuf,
    },

    /// Print ready-to-paste launch flags for a harness kind or a named
    /// launcher — flags only, never a program.
    Flags {
        /// A harness kind (`claude`, `codex`) or a launcher name.
        #[arg(long, value_name = "KIND-OR-LAUNCHER")]
        harness: String,
        #[arg(long, value_name = "REL")]
        node: Option<String>,
        #[arg(long, default_value = ".")]
        path: PathBuf,
        /// Also print the flag that appends the same lane file to every
        /// subagent the launch starts (Claude Code only, print mode only);
        /// a harness without such a flag gets a note and no flag.
        #[arg(long)]
        workers: bool,
        /// Enable prefix delivery for this invocation.
        #[arg(long, conflicts_with = "no_prefix")]
        use_prefix: bool,
        /// Disable prefix delivery for this invocation.
        #[arg(long, conflicts_with = "use_prefix")]
        no_prefix: bool,
        /// Agy carrier: hook or agent.
        #[arg(long, value_parser = crate::commands::agent::prefix_flags::carrier_arg, value_name = "hook|agent")]
        agy_carrier: Option<vibe_core::manifest::AgyCarrierMode>,
    },

    /// Write this node's generated subagent types (`vibe-worker`,
    /// `vibe-executor`) into `.claude/agents/`, or with `--check` report
    /// whether the files there are current, writing nothing.
    Types {
        #[arg(long, value_name = "REL")]
        node: Option<String>,
        #[arg(long, default_value = ".")]
        path: PathBuf,
        /// Report only, write nothing; exits non-zero when a type file is
        /// stale, missing or not generated by vibe.
        #[arg(long)]
        check: bool,
    },
}
