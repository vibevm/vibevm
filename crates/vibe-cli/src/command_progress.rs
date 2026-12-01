//! Closed command-level progress policy for the CLI composition root.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-060#COMMAND-COVERAGE");

use crate::cli::{
    AgentCommand, AgenticSubcommand, AiuiSubcommand, BinCmd, CacheSubcommand, Command, DocCommand,
    DocShellCommand, ExtensionsCommand, McpSubcommand, PrefsSubcommand, ProgressFormat,
    ProgressSubcommand, PromptCommand, RegistryRemoveTarget, RegistrySubcommand, ScrapeCommand,
    ScrapeContractCommand, ShowSubcommand, SkillSubcommand, StorageCommand, UserCommand,
    VvmSubcommand, WorkspaceSubcommand,
};
use crate::commands::facts::FactsSubcommand;
use crate::commands::refactor::RefactorCommand;
use crate::output::{Context, ProgressMode};
use specmark::spec;
use vibe_core::progress::{Progress, ProgressTask};

/// Every top-level Clap command, used by the policy-inventory regression.
#[cfg(test)]
pub(crate) const TOP_LEVEL_COMMANDS: &[&str] = &[
    "agent",
    "agentic",
    "ai",
    "aiui",
    "app",
    "artifacts",
    "bin",
    "build",
    "cache",
    "check",
    "clean",
    "command",
    "contrib",
    "create",
    "deploy",
    "deployments",
    "dl",
    "doc",
    "explain",
    "extensions",
    "facts",
    "frame",
    "friends",
    "generate",
    "hook",
    "init",
    "install",
    "kit",
    "lang",
    "list",
    "mcp",
    "outdated",
    "package",
    "prefs",
    "progress",
    "prompt",
    "publish",
    "query",
    "refactor",
    "registry",
    "reinstall",
    "remap",
    "repo",
    "requirements",
    "run",
    "scrape",
    "search",
    "secrets",
    "select",
    "self",
    "shell",
    "show",
    "skill",
    "specmap",
    "storage",
    "term",
    "test",
    "tg",
    "tool",
    "tools",
    "trace",
    "transfers",
    "tree",
    "undeploy",
    "uninstall",
    "update",
    "user",
    "validate",
    "vars",
    "verify",
    "version",
    "why",
    "workspace",
];

/// How the composition root may observe one typed command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommandPolicy {
    /// Constant metadata such as the binary version needs no observer.
    SilentMetadata,
    /// Bounded metadata whose normal output is sufficient.
    FastMetadata,
    /// The command already owns a truthful overall progress task.
    ExistingRoot,
    /// A finite invocation gets one plain stderr liveness fallback.
    FiniteFallback(&'static str),
    /// A finite invocation whose own output is synchronized with the
    /// renderer: the same named fallback root, drawn with bars on an
    /// interactive terminal (PROP-065 `#display`).
    InteractiveFallback(&'static str),
    /// A TUI or other interface owns the terminal until it exits.
    Interactive,
    /// A long-lived server or stdio protocol owns its streams.
    PersistentProtocol,
    /// A child process owns inherited terminal streams and exit status.
    TerminalPassthrough,
}

impl CommandPolicy {
    /// Selects the renderer without consulting ambient process state.
    pub(crate) fn progress_mode(
        self,
        stderr_interactive: bool,
        explicitly_disabled: bool,
    ) -> ProgressMode {
        if explicitly_disabled {
            return ProgressMode::Disabled;
        }
        match self {
            Self::ExistingRoot | Self::InteractiveFallback(_) if stderr_interactive => {
                ProgressMode::Interactive
            }
            Self::ExistingRoot
            | Self::FiniteFallback(_)
            | Self::InteractiveFallback(_)
            | Self::Interactive
            | Self::PersistentProtocol
            | Self::TerminalPassthrough => ProgressMode::Plain,
            Self::FastMetadata | Self::SilentMetadata => ProgressMode::Disabled,
        }
    }

    fn fallback_label(self) -> Option<&'static str> {
        match self {
            Self::FiniteFallback(label) | Self::InteractiveFallback(label) => Some(label),
            _ => None,
        }
    }
}

/// Select a safe policy from typed command variants only.
///
/// `terminal_attached` is supplied by the composition root so the default
/// `tree` route can distinguish its TUI from its redirected plain rendering.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-060#COMMAND-COVERAGE")]
pub(crate) fn policy(command: &Command, terminal_attached: bool) -> CommandPolicy {
    use CommandPolicy::{
        ExistingRoot, FastMetadata, FiniteFallback, Interactive, InteractiveFallback,
        PersistentProtocol, SilentMetadata, TerminalPassthrough,
    };

    match command {
        Command::Kit(_) => FiniteFallback("Command kit"),
        Command::Init(_) => FiniteFallback("Command init"),
        Command::List(_) => FiniteFallback("Command list"),
        Command::Extensions(args) => match &args.command {
            None => FastMetadata,
            Some(ExtensionsCommand::Compile(_)) => FiniteFallback("Command extensions compile"),
            Some(ExtensionsCommand::Analyze(_)) => FiniteFallback("Command extensions analyze"),
        },
        Command::Validate(_) => FiniteFallback("Command validate"),
        Command::Install(args)
            if !args.global || args.packages.iter().any(|p| p.starts_with("mcp:")) =>
        {
            ExistingRoot
        }
        // A global application install runs the step panel of PROP-065
        // `#display`, so its own output is synchronized with the renderer.
        Command::Install(_) => InteractiveFallback("Command global install"),
        Command::Generate(_) => FiniteFallback("Command generate"),
        Command::Build(_) => FiniteFallback("Command build"),
        Command::Test(_) => FiniteFallback("Command test"),
        Command::Run(_) => TerminalPassthrough,
        Command::App(args) => match &args.command {
            crate::cli::AppCommand::Installers { .. }
            | crate::cli::AppCommand::Launchers { .. }
            | crate::cli::AppCommand::Icon { .. }
            | crate::cli::AppCommand::ImportDesktop { .. }
            | crate::cli::AppCommand::List
            | crate::cli::AppCommand::Plan { .. }
            | crate::cli::AppCommand::Steps { .. }
            | crate::cli::AppCommand::Describe { .. }
            | crate::cli::AppCommand::Runs { .. }
            | crate::cli::AppCommand::Work { .. }
            | crate::cli::AppCommand::Errors
            | crate::cli::AppCommand::Outdated { .. }
            | crate::cli::AppCommand::Alternatives { .. }
            // One version list of one package at most, and none at all
            // under `--installed` or inside the TTL (PROP-075
            // `#VERSIONS-LIST-OUTPUT`).
            | crate::cli::AppCommand::Versions(_)
            // One home index and the version files of one directory are
            // read; the lines go to stdout and nothing may draw beside
            // them, because a shell evaluates them (PROP-075
            // `#ACTIVATION-ENV-OUTPUT`).
            | crate::cli::AppCommand::Env(_) => FastMetadata,
            // One file of the home is read or replaced; nothing to show.
            crate::cli::AppCommand::Collection { .. }
            | crate::cli::AppCommand::Pin { .. }
            | crate::cli::AppCommand::Unpin { .. }
            | crate::cli::AppCommand::Launcher { .. } => FastMetadata,
            crate::cli::AppCommand::Use { .. } => FiniteFallback("Command app use"),
            // The two sides of each entry are ordinary steps with their own
            // logs (PROP-075 `#MIGRATION-DECLARATION`).
            crate::cli::AppCommand::Migrate(_) => FiniteFallback("Command app migrate"),
            // An adapter verb is an ordinary step with its own log
            // (PROP-075 `#ECOSYSTEM-ADAPTER`).
            crate::cli::AppCommand::Extras(_) => FiniteFallback("Command app extras"),
            crate::cli::AppCommand::Modify { .. } => FiniteFallback("Command app modify"),
            crate::cli::AppCommand::Resume { .. } => FiniteFallback("Command app resume"),
            crate::cli::AppCommand::Expose { .. }
            | crate::cli::AppCommand::Hide { .. }
            | crate::cli::AppCommand::Mark { .. }
            | crate::cli::AppCommand::Hold { .. }
            | crate::cli::AppCommand::Unhold { .. }
            | crate::cli::AppCommand::Rollback { .. } => FiniteFallback("Command app state"),
            crate::cli::AppCommand::Autoremove { .. } => FiniteFallback("Command app autoremove"),
            crate::cli::AppCommand::Run { .. }
            | crate::cli::AppCommand::Start { .. }
            // The command replaces this process and owns the terminal.
            | crate::cli::AppCommand::Exec(_) => TerminalPassthrough,
            crate::cli::AppCommand::Running | crate::cli::AppCommand::Export(_) => FastMetadata,
            // Each row is an ordinary `install -g` with its step panel.
            crate::cli::AppCommand::Import(_) => InteractiveFallback("Command app import"),
            crate::cli::AppCommand::Stop { .. } => FiniteFallback("Command app stop"),
            // A line stream over stdout until stdin closes, like a protocol
            // server: nothing may draw beside it.
            crate::cli::AppCommand::Watch => PersistentProtocol,
        },
        Command::Create(_) => FiniteFallback("Command create"),
        Command::Verify(_) => FiniteFallback("Command verify"),
        Command::Package(_) => FiniteFallback("Command package"),
        Command::Deploy(_) => FiniteFallback("Command deploy"),
        Command::Undeploy(_) => FiniteFallback("Command undeploy"),
        Command::Deployments => FiniteFallback("Command deployments"),
        Command::Clean(_) => FiniteFallback("Command clean"),
        Command::Scrape(args) => match &args.command {
            None => FiniteFallback("Command scrape"),
            Some(ScrapeCommand::Contract(contract)) => match &contract.command {
                ScrapeContractCommand::Init(_) => FiniteFallback("Command scrape contract init"),
                ScrapeContractCommand::Check(_) => FiniteFallback("Command scrape contract check"),
            },
        },
        Command::Outdated(_) => FiniteFallback("Command outdated"),
        Command::Search(_) => FiniteFallback("Command search"),
        Command::Mcp(args) => match &args.command {
            McpSubcommand::Serve(_) => PersistentProtocol,
            McpSubcommand::Enable(_) => FiniteFallback("Command mcp enable"),
            McpSubcommand::Disable(_) => FiniteFallback("Command mcp disable"),
            McpSubcommand::Install(_) => FiniteFallback("Command mcp install"),
            McpSubcommand::Status(_) => FiniteFallback("Command mcp status"),
            McpSubcommand::Upgrade(_) => FiniteFallback("Command mcp upgrade"),
            McpSubcommand::Uninstall(_) => FiniteFallback("Command mcp uninstall"),
        },
        Command::Aiui(args) => match &args.command {
            AiuiSubcommand::Render(_) => FiniteFallback("Command aiui render"),
            AiuiSubcommand::State(_) => FiniteFallback("Command aiui state"),
            AiuiSubcommand::Open(_) => FiniteFallback("Command aiui open"),
            AiuiSubcommand::Send(_) => FiniteFallback("Command aiui send"),
            AiuiSubcommand::Snapshot(_) => FiniteFallback("Command aiui snapshot"),
            AiuiSubcommand::Wait(_) => FiniteFallback("Command aiui wait"),
            AiuiSubcommand::Close(_) => FiniteFallback("Command aiui close"),
            AiuiSubcommand::Inspect(_) => FiniteFallback("Command aiui inspect"),
            AiuiSubcommand::PtyStop(_) => FiniteFallback("Command aiui pty-stop"),
            AiuiSubcommand::PtyStart(_) => FiniteFallback("Command aiui pty-start"),
            AiuiSubcommand::Scrollbar(_) => FiniteFallback("Command aiui scrollbar"),
        },
        Command::Term(_) | Command::Frame(_) | Command::Shell(_) => TerminalPassthrough,
        // One startup file is read and replaced, or the block goes to
        // stdout; nothing to show either way.
        Command::Hook(_) => FastMetadata,
        Command::Storage(args) => match &args.command {
            StorageCommand::List => FastMetadata,
            StorageCommand::Add { .. } => FiniteFallback("Command storage add"),
            StorageCommand::Attach { .. } => FiniteFallback("Command storage attach"),
            StorageCommand::Detach { .. } => FiniteFallback("Command storage detach"),
            StorageCommand::Move { .. } => FiniteFallback("Command storage move"),
            StorageCommand::Gc { .. } => FiniteFallback("Command storage gc"),
        },
        Command::Agent(args) => match &args.command {
            AgentCommand::List | AgentCommand::Presets => FastMetadata,
            AgentCommand::Use { .. } => FiniteFallback("Command agent use"),
            AgentCommand::Add { .. } => FiniteFallback("Command agent add"),
            AgentCommand::Remove { .. } => FiniteFallback("Command agent remove"),
            // The launched harness owns the terminal until it exits, and on
            // a POSIX host this process is replaced by it.
            AgentCommand::Launch(_) => TerminalPassthrough,
        },
        Command::Skill(args) => match &args.command {
            SkillSubcommand::List(_) => FastMetadata,
            SkillSubcommand::Status(_) => FastMetadata,
            SkillSubcommand::Enable(_) => FiniteFallback("Command skill enable"),
            SkillSubcommand::Disable(_) => FiniteFallback("Command skill disable"),
            SkillSubcommand::Install(_) => FiniteFallback("Command skill install"),
            SkillSubcommand::Uninstall(_) => FiniteFallback("Command skill uninstall"),
        },
        Command::Agentic(args) => match &args.command {
            AgenticSubcommand::Explain(_) => FiniteFallback("Command agentic explain"),
        },
        Command::Drain(_) => FiniteFallback("Command command"),
        Command::Uninstall(_) => FiniteFallback("Command uninstall"),
        Command::Update(args) if args.global => InteractiveFallback("Command global update"),
        Command::Update(_) => FiniteFallback("Command update"),
        Command::Reinstall(_) => FiniteFallback("Command reinstall"),
        Command::Check(_) => FiniteFallback("Command check"),
        // `build` runs one node's compile and one transaction, `init` writes
        // one authored file; the five read-only verbs open a bounded set of
        // files and print.
        Command::Prompt(args) => match &args.command {
            PromptCommand::Init { .. } => FiniteFallback("Command prompt init"),
            PromptCommand::Build { .. } => FiniteFallback("Command prompt build"),
            PromptCommand::Compose { .. } => FiniteFallback("Command prompt compose"),
            PromptCommand::Types { .. } => FiniteFallback("Command prompt types"),
            PromptCommand::Check { .. }
            | PromptCommand::Prepare { .. }
            | PromptCommand::Capture { .. }
            | PromptCommand::Path { .. }
            | PromptCommand::Flags { .. } => FastMetadata,
        },
        Command::Doc(args) => match &args.command {
            DocCommand::Build(_) => FiniteFallback("Command doc build"),
            DocCommand::BuildSite(_) => FiniteFallback("Command doc build-site"),
            DocCommand::Check(_) => FiniteFallback("Command doc check"),
            DocCommand::Manifest(_) => FastMetadata,
            DocCommand::Serve(args) if args.print_shell => {
                FiniteFallback("Command doc serve --print-shell")
            }
            DocCommand::Serve(_) => PersistentProtocol,
            DocCommand::Shell(args) => match &args.command {
                None | Some(DocShellCommand::Status(_)) => FastMetadata,
                Some(DocShellCommand::Install(_)) => FiniteFallback("Command doc shell install"),
            },
            DocCommand::Surface(_) => FiniteFallback("Command doc surface"),
            DocCommand::Diff(_) => FiniteFallback("Command doc diff"),
            DocCommand::Todo(_) => FiniteFallback("Command doc todo"),
        },
        Command::Facts(args) => match &args.command {
            FactsSubcommand::Check(_)
            | FactsSubcommand::List { .. }
            | FactsSubcommand::Get { .. }
            | FactsSubcommand::Set { .. }
            | FactsSubcommand::Rm { .. }
            | FactsSubcommand::Sync { .. }
            | FactsSubcommand::Adopt { .. }
            | FactsSubcommand::Clean { .. }
            | FactsSubcommand::Report { .. } => FiniteFallback("Command facts"),
        },
        Command::Requirements(_) => FiniteFallback("Command requirements"),
        Command::Why(_) => FiniteFallback("Command why"),
        Command::Refactor(args) => match &args.command {
            RefactorCommand::PlanMigration(_) | RefactorCommand::MigrationOperation(_) => {
                SilentMetadata
            }
            RefactorCommand::ConvertSource(_)
            | RefactorCommand::ConvertPackageSrc(_)
            | RefactorCommand::ConvertSpecSrc(_) => FiniteFallback("Command refactor"),
        },
        Command::Friends(_) => FiniteFallback("Command friends"),
        Command::Show(args) => match &args.command {
            ShowSubcommand::ConfigurationPreview(_)
            | ShowSubcommand::ConfigurationPreviewV2(_)
            | ShowSubcommand::ConfigurationData(_)
            | ShowSubcommand::Effective(_)
            | ShowSubcommand::Config(_)
            | ShowSubcommand::Features(_)
            | ShowSubcommand::Subskills(_)
            | ShowSubcommand::Purls(_)
            | ShowSubcommand::SourcePath(_) => FiniteFallback("Command show"),
        },
        Command::Prefs(args) => match &args.command {
            None | Some(PrefsSubcommand::Ui(_)) => Interactive,
            Some(PrefsSubcommand::Set(_)) => FiniteFallback("Command prefs set"),
            Some(PrefsSubcommand::Migrate(_)) => FiniteFallback("Command prefs migrate"),
            Some(
                PrefsSubcommand::Get(_)
                | PrefsSubcommand::List(_)
                | PrefsSubcommand::Check(_)
                | PrefsSubcommand::ShowOrigins(_),
            ) => FastMetadata,
        },
        Command::Tree(args) if args.terminal && !args.plain => TerminalPassthrough,
        Command::Tree(args) if args.plain || !terminal_attached => FiniteFallback("Command tree"),
        Command::Tree(_) => Interactive,
        // Both remap views read the rows the composition root already
        // loaded and print them; there is no work to show.
        Command::Remap(_) => FastMetadata,
        Command::Lang { .. } => FastMetadata,
        Command::Tg(args) => crate::commands::tg_progress::policy(args),
        Command::Publish(_) => InteractiveFallback("Publishing package"),
        Command::Repo(_) => FastMetadata,
        Command::Contrib if terminal_attached => Interactive,
        Command::Contrib | Command::Torrent(_) => FastMetadata,
        Command::Registry(args) => match &args.command {
            None => FastMetadata,
            Some(sub) => match sub {
                RegistrySubcommand::Spot { spot, .. } => {
                    crate::commands::tg_progress::spot_policy(&spot.command)
                }
                RegistrySubcommand::Publish(_) => InteractiveFallback("Publishing package"),
                RegistrySubcommand::Sync(_)
                | RegistrySubcommand::List(_)
                | RegistrySubcommand::Add(_)
                | RegistrySubcommand::SetMirror(_)
                | RegistrySubcommand::Test(_)
                | RegistrySubcommand::Redirect(_)
                | RegistrySubcommand::RedirectSync(_)
                | RegistrySubcommand::RedirectUpdate(_)
                | RegistrySubcommand::Mirror(_)
                | RegistrySubcommand::Alias(_)
                | RegistrySubcommand::Vendor(_) => FiniteFallback("Command registry"),
                RegistrySubcommand::Remove(remove) => match &remove.target {
                    RegistryRemoveTarget::Registry(_) | RegistryRemoveTarget::Mirror(_) => {
                        FiniteFallback("Command registry")
                    }
                },
            },
        },
        Command::Cache(args) => match &args.command {
            CacheSubcommand::Path
            | CacheSubcommand::List
            | CacheSubcommand::Add(_)
            | CacheSubcommand::Clean(_)
            | CacheSubcommand::Check(_)
            | CacheSubcommand::Import(_) => FiniteFallback("Command cache"),
        },
        Command::Workspace(args) => match &args.command {
            WorkspaceSubcommand::Publish(_) => FiniteFallback("Command workspace publish"),
        },
        Command::Vvm(args) => match &args.command {
            VvmSubcommand::Install(_)
            | VvmSubcommand::Bootstrap(_)
            | VvmSubcommand::Update(_)
            | VvmSubcommand::Reinstall(_)
            | VvmSubcommand::Gc(_)
            | VvmSubcommand::Px(_) => ExistingRoot,
            VvmSubcommand::Import(_) => FiniteFallback("Command self import"),
            VvmSubcommand::Use(_) => FiniteFallback("Command self use"),
            VvmSubcommand::Rollback => FiniteFallback("Command self rollback"),
            VvmSubcommand::Doctor(_) => FiniteFallback("Command self doctor"),
            VvmSubcommand::Apply(_) => FiniteFallback("Command self apply"),
            VvmSubcommand::Remove(_) => FiniteFallback("Command self remove"),
            VvmSubcommand::Relocate(_) => FiniteFallback("Command self relocate"),
            VvmSubcommand::Ls
            | VvmSubcommand::Current
            | VvmSubcommand::Which(_)
            | VvmSubcommand::Source(_)
            | VvmSubcommand::Env(_) => FastMetadata,
            VvmSubcommand::Releases(_) => FiniteFallback("Command self releases"),
        },
        Command::Tools { .. } => FiniteFallback("Command tools"),
        Command::Bin { cmd } => match cmd {
            BinCmd::List => FiniteFallback("Command bin list"),
            BinCmd::Path { .. } => FiniteFallback("Command bin path"),
            BinCmd::Build { .. } => FiniteFallback("Command bin build"),
            BinCmd::Exec { .. } => TerminalPassthrough,
        },
        Command::Explain(_) => FiniteFallback("Command explain"),
        Command::Query(_) => FiniteFallback("Command query"),
        Command::Select(_) => FiniteFallback("Command select"),
        Command::Specmap(_) => FiniteFallback("Command specmap"),
        Command::Trace { .. } => TerminalPassthrough,
        Command::Vars(_) => FastMetadata,
        Command::Artifacts(_) => FiniteFallback("Command artifacts"),
        // PROP-068 `#dl`: its own phase rows and the transfer bar.
        Command::Dl(_) => ExistingRoot,
        // PROP-068 `#proxy-tool`: `exec` hands the terminal to a child and
        // `serve` waits for Ctrl-C — neither is a progress-bearing run.
        Command::Tool(_) => FastMetadata,
        Command::Transfers(args) => match args.command {
            Some(crate::cli::TransfersCommand::Watch) => PersistentProtocol,
            _ => FastMetadata,
        },
        Command::Progress(args) => match &args.command {
            ProgressSubcommand::Scan(_)
            | ProgressSubcommand::Check(_)
            | ProgressSubcommand::Report(_)
            | ProgressSubcommand::Mirror(_)
            | ProgressSubcommand::Weave(_)
            | ProgressSubcommand::Rescan(_)
            | ProgressSubcommand::Baseline(_)
            | ProgressSubcommand::Resume(_)
            | ProgressSubcommand::Gate(_)
            | ProgressSubcommand::Seal(_) => FiniteFallback("Command progress"),
        },
        Command::User(args) => match args.command {
            UserCommand::Init => FiniteFallback("Command user init"),
            UserCommand::Status => FastMetadata,
            UserCommand::Override(_) | UserCommand::Enable { .. } | UserCommand::Disable { .. } => {
                FastMetadata
            }
        },
        Command::Ai(_) | Command::Secrets(_) => FastMetadata,
        Command::Version => SilentMetadata,
    }
}

/// Which of this invocation's standard streams are terminals, read once at
/// the composition root so nothing below consults the ambient process.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Streams {
    /// Standard output: decides a command's own interface policy.
    pub(crate) stdout: bool,
    /// Standard error: decides whether progress may manage the cursor.
    pub(crate) stderr: bool,
    /// Standard input: decides whether a panel may read keys
    /// (PROP-065 `#display`).
    pub(crate) stdin: bool,
}

/// Resolve the documented flag/environment opt-out without ambient reads.
pub(crate) fn progress_disabled(flag: bool, environment: Option<&str>) -> bool {
    flag || environment.is_some_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )
    })
}

/// Resolve `--progress-format` over `VIBE_PROGRESS_FORMAT`: whether the
/// machine renderer is selected (PROP-060 `#MACHINE-STREAM`).
pub(crate) fn machine_format(flag: Option<ProgressFormat>, environment: Option<&str>) -> bool {
    match flag {
        Some(format) => format == ProgressFormat::Json,
        None => environment.is_some_and(|value| value.trim().eq_ignore_ascii_case("json")),
    }
}

/// Configure the invocation renderer and establish any finite fallback root.
/// Ambient terminal/environment reads are resolved by `main` and arrive here
/// only as values. The machine renderer replaces the human one in every
/// output mode unless progress is explicitly disabled.
pub(crate) fn configure_context(
    root: Context,
    command: &Command,
    verbose: bool,
    streams: Streams,
    disabled: bool,
    machine: bool,
) -> (Context, CommandActivity) {
    let policy = policy(command, streams.stdout);
    let root = root.with_terminal_input(streams.stdin);
    let root = if machine && !disabled {
        root.with_machine_progress()
    } else {
        root.with_progress(verbose, policy.progress_mode(streams.stderr, disabled))
    };
    let activity = CommandActivity::start(&root, policy);
    let scoped = activity.scoped_context(&root);
    (scoped, activity)
}

/// Owns the generic finite-command root until dispatch returns.
pub(crate) struct CommandActivity {
    task: Option<ProgressTask>,
}

impl CommandActivity {
    pub(crate) fn start(ctx: &Context, policy: CommandPolicy) -> Self {
        Self::start_with(&ctx.progress(), policy)
    }

    fn start_with(progress: &Progress, policy: CommandPolicy) -> Self {
        let task = policy.fallback_label().map(|label| progress.task(label));
        Self { task }
    }

    /// Put command-specific phases beneath the generic finite fallback.
    pub(crate) fn scoped_context(&self, ctx: &Context) -> Context {
        self.task.as_ref().map_or_else(
            || ctx.clone(),
            |task| ctx.with_progress_scope(task.progress()),
        )
    }

    /// Terminalize before ordinary error rendering starts.
    pub(crate) fn complete(&self, succeeded: bool) {
        if let Some(task) = &self.task {
            if succeeded {
                task.finish();
            } else {
                task.fail("command failed");
            }
        }
    }
}

#[cfg(test)]
#[path = "command_progress/tests.rs"]
mod tests;
