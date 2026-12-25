#![deny(unsafe_code)]
//! Top-level command grammar, exported through the existing cli module.
specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#command-summary");
use super::*;

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Manage reference-only local AI connection metadata.
    #[command(display_order = grouped_help::INTEGRATIONS)]
    Ai(AiArgs),
    /// Manage protected local keyring metadata and values without disclosure.
    #[command(display_order = grouped_help::PLUMBING)]
    Secrets(SecretsArgs),
    /// Set or show the CLI/TUI language (<lang>: short alias or locale, e.g. en, ru, ru_RU)
    #[command(after_help = "Examples:\n  vibe lang\n  vibe lang ru_RU\n  vibe lang en_US")]
    #[command(display_order = grouped_help::PLUMBING)]
    Lang { lang: Option<String> },
    /// Manage Telegram user accounts and local Spot history cache (`PROP-088`).
    #[command(display_order = grouped_help::INTEGRATIONS)]
    Tg(TgArgs),
    /// Create and validate an explicit local corporate-kit recipe without installing.
    #[command(display_order = grouped_help::AUTHORING)]
    Kit(KitArgs),
    /// Scaffold a new vibevm project in the target directory.
    #[command(display_order = grouped_help::AUTHORING)]
    Init(InitArgs),

    /// List the packages recorded in the project's lockfile.
    #[command(display_order = grouped_help::PACKAGES)]
    List(ListArgs),
    /// Portable package archives.
    #[command(display_order = grouped_help::PACKAGES)]
    Pkg(PkgArgs),

    /// List every extension declaration in the selected installed world.
    #[command(display_order = grouped_help::PACKAGES)]
    Extensions(ExtensionsArgs),

    /// Validate the workspace, without network access or materialisation.
    #[command(display_order = grouped_help::AUTHORING)]
    Validate(LifecycleArgs),

    /// Install one or more packages into the current project.
    #[command(display_order = grouped_help::PACKAGES)]
    Install(Box<InstallArgs>),

    /// Run the default lifecycle through generated-source production.
    #[command(display_order = grouped_help::AUTHORING)]
    Generate(LifecycleArgs),

    /// Run the default lifecycle through deterministic build work.
    #[command(display_order = grouped_help::AUTHORING)]
    Build(LifecycleArgs),

    /// Run the default lifecycle through deterministic tests.
    #[command(display_order = grouped_help::AUTHORING)]
    Test(LifecycleArgs),

    /// Run one explicit host command declared by `[[command]]` in `vibe.toml`.
    #[command(display_order = grouped_help::AUTHORING)]
    Run(RunArgs),

    /// List and run launchers of an already installed user application.
    #[command(display_order = grouped_help::AUTHORING)]
    App(AppArgs),

    /// Start an interactive shell with installed applications on PATH and the
    /// given per-shell provider choices (`--use SLOT=KEY`).
    #[command(long_about = shell::LONG_ABOUT)]
    #[command(display_order = grouped_help::PLUMBING)]
    Shell(ShellArgs),

    /// Install a prompt hook that applies the project's application
    /// versions on directory change (PROP-075 `#ACTIVATION-HOOK`): one
    /// managed block in that shell's startup file, and nothing outside it.
    #[command(display_order = grouped_help::WORKSPACES)]
    Hook(HookArgs),

    /// Show which remap rows are active and why one fetch resolves where
    /// it does (PROP-066).
    #[command(display_order = grouped_help::WORKSPACES)]
    Remap(RemapArgs),

    /// Manage the storage libraries that hold installed applications: list,
    /// add, attach, detach, move an installation between them, and gc.
    #[command(display_order = grouped_help::WORKSPACES)]
    Storage(StorageArgs),

    /// Configure the coding agents that run the agent steps of application
    /// installers (PROP-064): list, presets, use, add, remove.
    #[command(display_order = grouped_help::INTEGRATIONS)]
    Agent(AgentArgs),
    /// Inspect live coding sessions, manage hooks and mark inbox items.
    #[command(display_order = grouped_help::INTEGRATIONS)]
    Agents(crate::commands::agents::Args),

    /// Run the default lifecycle through agentic creation.
    #[command(display_order = grouped_help::AUTHORING)]
    Create(LifecycleArgs),

    /// Run the default lifecycle through output verification.
    #[command(display_order = grouped_help::AUTHORING)]
    Verify(LifecycleArgs),

    /// Run the default lifecycle through distributable assembly.
    #[command(display_order = grouped_help::PACKAGES)]
    Package(LifecycleArgs),

    /// Run all nine default-lifecycle phases through deployment, then
    /// reconcile the selected deploy profile's targets. `--plan` reports
    /// the planned work read-only instead of running the chain.
    #[command(display_order = grouped_help::PACKAGES)]
    Deploy(DeployArgs),

    /// Reverse the selected deploy profile: remove every receipt-owned
    /// resource, in reverse dependency order. It removes only what a
    /// receipt still owns, and refuses a path changed after deployment.
    #[command(display_order = grouped_help::PACKAGES)]
    Undeploy(UndeployArgs),

    /// List the deployments this machine holds receipts for — project,
    /// profile, target, generation, status, scope and timestamps. Never
    /// secrets. Read-only; `--json` emits the machine form.
    #[command(display_order = grouped_help::PACKAGES)]
    Deployments,

    /// Remove the derived prompt state — dependency slots and generated
    /// boot artifacts — keeping every authored file, the lock, and the
    /// machine cache. Any lifecycle phase may follow the clean prefix.
    #[command(display_order = grouped_help::PLUMBING)]
    Clean(CleanArgs),

    /// Plan or perform terminal removal of the selected VibeVM project layer.
    /// `attach` and `detach` remain reserved for a future live-tool surface.
    #[command(display_order = grouped_help::PLUMBING)]
    Scrape(ScrapeArgs),

    /// Show installed packages whose registry-side latest version is
    /// newer than what the lockfile currently pins. Read-only — does
    /// not touch the lockfile or fetch package content. Per
    /// PROP-003 §M1.10.
    #[command(display_order = grouped_help::PACKAGES)]
    Outdated(OutdatedArgs),

    /// Search the configured `[[registry]]` entries for packages whose
    /// description, name, keywords, or capabilities match a query.
    /// Walks each registry's index server (resolved via
    /// `VIBEVM_INDEX_URL_<R>` per PROP-005); registries without an
    /// index URL or unreachable servers are reported but do not abort
    /// the run. Per ROADMAP §M2.10.
    #[command(display_order = grouped_help::PACKAGES)]
    Search(SearchArgs),

    /// Start the MCP (Model Context Protocol) server over stdio,
    /// exposing the project's lockfile and active subskills to a
    /// connected coding agent (Claude Code, Cursor, etc.). Per
    /// PROP-004 §5.1 / ROADMAP §M1.7. Reads JSON-RPC 2.0 requests
    /// line-by-line from stdin; writes responses to stdout.
    #[command(display_order = grouped_help::INTEGRATIONS)]
    Mcp(McpArgs),

    /// The agent-facing observation surface (PROP-042). `vibe aiui render`
    /// renders the `vibe tree` TUI headlessly to a symbolic snapshot (text or
    /// cells) — no terminal, deterministic — so an agent can *see* the
    /// interface and golden tests can diff it. Read-only.
    #[command(display_order = grouped_help::INTEGRATIONS)]
    Aiui(AiuiArgs),

    /// Launch the vibeterm terminal app hosting a detected interactive shell
    /// (Windows prefers PowerShell 7 `pwsh`; unix uses `$SHELL`). The terminal an
    /// agent or human can observe; `--exec` overrides the shell (PROP-042 §5).
    #[command(display_order = grouped_help::PLUMBING)]
    Term(TermArgs),

    /// Launch the vibeframe terminal — the simple terminal frame VibeTree runs
    /// in (a copy of vibeterm's minimal single-window terminal). Same flags as
    /// `term`; hosts the detected shell or `--exec`.
    #[command(display_order = grouped_help::PLUMBING)]
    Frame(TermArgs),

    /// Project package-declared skills into coding agents — vibevm's
    /// standalone mode (PROP-018 §2.6). `vibe skill list` shows what the
    /// installed packages (and the project itself) declare via `[[skill]]`;
    /// `vibe skill install` writes each into the target agents' skill
    /// directories. No LLM required.
    #[command(display_order = grouped_help::INTEGRATIONS)]
    Skill(SkillArgs),

    /// Compose an LLM instruction for the calling agent and park it in the
    /// relay — vibevm's agentic mode (PROP-018 §2.7, §2.10). vibevm has no
    /// inference engine yet, so `vibe agentic explain` does not act: it
    /// queues a project-explanation task that the agent fetches with
    /// `vibe command` and runs on its own LLM.
    #[command(display_order = grouped_help::INTEGRATIONS)]
    Agentic(AgenticArgs),

    /// Drain the agentic relay: print the instruction a `vibe agentic …`
    /// command parked in `.vibe/agentic/command.md` (PROP-018 §2.7) and
    /// clear the slot. Prints "no pending command" when the mailbox is
    /// empty. The calling agent runs this, then carries out the printed
    /// instruction.
    #[command(name = "command")]
    #[command(display_order = grouped_help::PLUMBING)]
    Drain(CommandArgs),

    /// Remove an installed package from the current project.
    #[command(display_order = grouped_help::PACKAGES)]
    Uninstall(UninstallArgs),

    /// Re-fetch and apply changes for one or more installed packages.
    #[command(display_order = grouped_help::PACKAGES)]
    Update(UpdateArgs),

    /// Recompute the materialised dependencies and the boot artifacts
    /// of a workspace without re-resolving (PROP-009 §2.10).
    #[command(display_order = grouped_help::PACKAGES)]
    Reinstall(ReinstallArgs),

    /// Run the spec-consistency linter against the project tree.
    #[command(display_order = grouped_help::INSPECTION)]
    Check(CheckArgs),

    /// Work with the cache-stable system-prompt prefix (PROP-076): build it
    /// explicitly, report its freshness read-only, prepare one request's
    /// bands, print an artifact's path, or print a harness's launch flags.
    #[command(display_order = grouped_help::INTEGRATIONS)]
    Prompt(PromptArgs),

    /// Work with a documentation package (PROP-057). `vibe doc check
    /// --examples` runs every documented command in a sandbox and compares
    /// its output with what the page promises, exactly.
    #[command(display_order = grouped_help::AUTHORING)]
    Doc(DocArgs),

    /// Inspect and edit the project's consumer-owned adoption-facts registry.
    #[command(display_order = grouped_help::INSPECTION)]
    Facts(crate::commands::facts::FactsArgs),

    /// One bounded, read-only metadata answer about what the selected
    /// project's specs declare and what it recorded about them (PROP-054
    /// `##REF-REQUIREMENTS-SURFACES`): per addressed fact its authoring
    /// status, this project's consumer adoption, and — with `--relations`
    /// — the edges a specmap carries. `--json` is the generated report
    /// exactly; combining the axes into a verdict is never this query's.
    #[command(display_order = grouped_help::INSPECTION)]
    Requirements(RequirementsArgs),
    /// Every unit that has a kind (`req`, `scenario`, `principle`, `prop`,
    /// `design`, `guide`) of the selected project and of the packages its
    /// lock selects, with kind, key, label, parent, space, digest and
    /// relations (PROP-078 ##UNITS-QUERY-SURFACES). `--json` prints the
    /// `vibe-units-report/1` document exactly.
    #[command(display_order = grouped_help::INSPECTION)]
    Units(UnitsArgs),
    /// Report requirement coverage for one change or spec address prefix.
    #[command(display_order = grouped_help::INSPECTION)]
    Coverage(CoverageArgs),
    /// The dialect editions this vibe reads, and the lowering of a project's
    /// dialect sources with its diagnostics (PROP-081). Reads no dependency and
    /// writes nothing.
    #[command(display_order = grouped_help::AUTHORING)]
    Dialect(crate::commands::dialect::DialectArgs),
    /// Read authored changes (PROP-071): `list`, `show <ID>` and
    /// `check [ID...]` report digests, documents, work items and whether
    /// each origin capture still matches the installed bytes. Read-only;
    /// `--json` prints the report document exactly.
    #[command(display_order = grouped_help::INSPECTION)]
    Change(ChangeArgs),

    /// Drive or inspect a consumer workflow.
    #[command(display_order = grouped_help::AUTHORING)]
    Workflow(WorkflowArgs),

    /// Explain why a package is in (or out of) this project's effective
    /// world: the admitting chain with its rule, or the blocked edges and
    /// what blocked them (PROP-050 ##VIBE-WHY).
    #[command(display_order = grouped_help::INSPECTION)]
    Why(crate::commands::why::WhyArgs),

    /// Copy an installed dependency's file or directory into this project and track it
    /// against the version it came from. To override one spec section, use `[layers]`
    /// in `vibe.toml` instead.
    #[command(display_order = grouped_help::AUTHORING)]
    Derive(crate::commands::derive::DeriveArgs),

    /// Meaning-preserving rewrites of authored source trees.
    #[command(display_order = grouped_help::AUTHORING)]
    Refactor(crate::commands::refactor::RefactorArgs),

    /// The sealed-circle report for one provider: open / sealed / the
    /// named circle, who actually befriends it, which grants its
    /// allow-friends rejects, and whether it is in the root's friend
    /// closure (PROP-050 ##ALLOW-FRIENDS-EXHAUSTIVE).
    #[command(display_order = grouped_help::PLUMBING)]
    Friends(crate::commands::friends::FriendsArgs),

    /// The declared process of a change (PROP-084): `vibe process status
    /// --change <id>` shows which artifacts of the change exist, which can
    /// be written now and which wait for another. Read-only; `--json`
    /// prints the `vibe-process-status/1` document exactly.
    #[command(display_order = grouped_help::INSPECTION)]
    Process(ProcessArgs),

    /// Use the declarations of an installed flow package.
    #[command(display_order = grouped_help::AUTHORING)]
    Flow(FlowArgs),

    /// Inspect computed project state (effective spec, configuration).
    #[command(display_order = grouped_help::WORKSPACES)]
    Show(ShowArgs),

    /// Inspect and edit application/user preferences — the three-level
    /// app-prefs store (`vibe-settings`, PROP-040 §8). `vibe prefs get/set/
    /// list/check/migrate` plus `vibe prefs show-origins`. Distinct from
    /// `vibe show config` (the project-config view).
    #[command(display_order = grouped_help::WORKSPACES)]
    Prefs(PrefsArgs),

    /// Analyze the resolved spec/dependency tree (PROP-036): the effective
    /// boot load type per package (`static` / `dynamic` / `none`), the
    /// transitive / condition / static-lane flags, the two boot lanes, and the
    /// in-place `@spec` markers. Read-only. `--json` emits the machine model
    /// (validated against the shipped `package-tree.schema.v1.json`); a
    /// non-tty or `--plain` renders a static ASCII tree.
    #[command(display_order = grouped_help::INSPECTION)]
    Tree(TreeArgs),

    /// Browse files in one or two panes (+simple, +full, or +zen).
    #[command(display_order = grouped_help::WORKSPACES)]
    Files(files::FilesArgs),

    /// Manage the registry cache (clone, sync).
    #[command(display_order = grouped_help::PACKAGES)]
    Registry(RegistryArgs),

    /// Browse configured repositories and packages.
    #[command(display_order = grouped_help::PACKAGES)]
    Repo(RepoArgs),

    /// Open Contribute, or summarize managed areas and packages without a terminal.
    #[command(visible_alias = "contribute")]
    #[command(display_order = grouped_help::AUTHORING)]
    Contrib,

    /// Manage local BitTorrent settings, packages and the foreground seeder.
    #[command(visible_alias = "bt")]
    #[command(display_order = grouped_help::PACKAGES)]
    Torrent(TorrentArgs),

    /// Publish a package (short form of `vibe registry publish`).
    #[command(display_order = grouped_help::PACKAGES)]
    Publish(RegistryPublishArgs),

    /// Operate on the machine-global package store `~/.vibe/cache/`
    /// (PROP-010 §2.8): `path` prints its root, `list` the
    /// offline-resolvable inventory, `add` pre-warms packages (and
    /// their dependency closure) into it without touching any project,
    /// `clean` reclaims space — all, by age, or by package, always as
    /// an explicit operator action. Top-level on purpose: the store is
    /// machine-global and its headline case is work that has no
    /// project yet.
    #[command(display_order = grouped_help::PACKAGES)]
    Cache(CacheArgs),

    /// Operate on a multi-package workspace (PROP-007). Today the one
    /// subcommand is `publish` — walk the workspace's self-publishing
    /// members in dependency order and publish each as its own
    /// repository.
    #[command(display_order = grouped_help::WORKSPACES)]
    Workspace(WorkspaceArgs),

    /// Manage and hydrate Git worktrees.
    #[command(visible_alias = "worktree", display_order = grouped_help::WORKSPACES)]
    Wt(wt::WtArgs),

    /// Manage vibevm's own versions on this machine — the VibeVM Version
    /// Manager (VVM, PROP-019). `vibe self install <selector>` builds and
    /// installs a version from source; `vibe self use` switches the active
    /// one; `vibe self ls` lists what is installed. Self-distribution: the
    /// `vibe` binary manages its own versions.
    #[command(name = "self")]
    #[command(display_order = grouped_help::PLUMBING)]
    Vvm(VvmArgs),

    /// The downloads of this machine: active ones with their last sample,
    /// the history, and a live feed (PROP-068).
    #[command(display_order = grouped_help::PLUMBING)]
    Transfers(TransfersArgs),

    /// The operations started with `--operation-id` under this settings
    /// root: `list` and `show <ID>` (PROP-073 `#OPERATION-QUERY`).
    #[command(visible_alias = "ops")]
    #[command(display_order = grouped_help::PLUMBING)]
    Operations(OperationsArgs),

    /// Download one file over HTTP(S) through vibe's own network stack —
    /// source policy, `[proxy]`, px, trust — with every phase of the route
    /// described (PROP-068 `#dl`). `--show` / `--headers` print the body or
    /// the response head; `--test-proxy` checks the configured proxy.
    #[command(display_order = grouped_help::PLUMBING)]
    Dl(DlArgs),

    /// The artifact drops of this machine (PROP-066 `#drops`):
    /// `vibe artifacts where [<package>]` prints where vibe releases and
    /// package payloads are expected, by exact file name.
    #[command(display_order = grouped_help::PLUMBING)]
    Artifacts(ArtifactsArgs),

    /// Lend a facility vibe runs for itself to a command you name: today
    /// the vibe-managed px, so `pip`, `npm` or `curl` reach the network
    /// through exactly the proxy vibe uses (`vibe tool px exec -- …`).
    #[command(display_order = grouped_help::PLUMBING)]
    Tool(ToolArgs),

    /// The registry of what this project can invoke: every `[[binary]]` and
    /// every `[[mcp_server]]` the installed packages declare, in one table.
    /// The boot lane already names which language disciplines are installed;
    /// this names what they brought that can be RUN. `--json` for agents.
    #[command(display_order = grouped_help::PLUMBING)]
    Tools {
        /// Emit the registry as JSON rather than a table.
        #[arg(long)]
        json: bool,
    },

    /// Build and dispatch the tools installed packages declare via
    /// `[[binary]]` (PROP-025): `list` the table, `build` (consent-gated)
    /// into the slot, `path` an artifact, `exec` through the project's
    /// lockfile — the rustup dispatch model.
    #[command(display_order = grouped_help::PLUMBING)]
    Bin {
        #[command(subcommand)]
        cmd: BinCmd,
    },

    /// Traceability explain over THIS tree (PROP-014 §2.6): build the
    /// specmap fresh in memory and render what implements, verifies,
    /// documents, or deviates from a spec unit or code symbol — the host's
    /// built-in answer to the canonical "which test verifies this rule?"
    /// (`vibe explain "spec://…#anchor"`). `--json` emits the raw one-hop
    /// subgraph; the default is the deterministic text view. Contrast
    /// `vibe trace`, a delegating alias to the installed stack's `trace`.
    #[command(display_order = grouped_help::INSPECTION)]
    Explain(ExplainArgs),

    /// Search the code↔spec map by independent filters (A5A-MAPSEARCH):
    /// `--uri` (exact spec address), `--symbol` (substring of a code
    /// symbol), and `--kind` (a code `item_kind` or a spec unit kind),
    /// AND-joined, over a hard result ceiling (`--limit`, default 50, max
    /// 200; no unbounded mode). None is required — bare `vibe query` shows a
    /// bounded slice of the whole map, with truncation named. The grep-like
    /// counterpart to `vibe explain` (a point lookup): `explain` looks at
    /// ONE target's subgraph; `query` FINDS the many nodes that fit.
    /// `--json` emits the machine-readable form. Read-only.
    #[command(display_order = grouped_help::INSPECTION)]
    Query(QueryArgs),

    /// Search the code↔spec map by a conjunctive predicate query and walk the
    /// bipartite graph (E-A5B-QUERYLANG) — the traversal layer over `vibe
    /// query`. `--where` carries the query: `uri:`/`symbol:`/`kind:` (the
    /// same filters as `query`), `scope:` (a `spec://` prefix), `has:`/`lacks:`
    /// (a verb an edge does/does not touch), and `depth:<0..3>` (an undirected
    /// walk; seeds stay at `d0`). Predicates are whitespace-AND-joined. Reach
    /// for `select` over `query` when the answer is relational — "every spec
    /// rule with NO verifier" (`lacks:verifies`), "the implementers of this
    /// rule and one hop around them" (`uri:… depth:1`); reach for `query` for
    /// a flat filter, and `explain` for one target's subgraph. `--json` emits
    /// the machine-readable form. Read-only.
    #[command(display_order = grouped_help::INSPECTION)]
    Select(SelectArgs),

    /// Find the source of a phrase or a file:line position.
    #[command(display_order = grouped_help::INSPECTION)]
    Where(crate::commands::where_cmd::WhereArgs),

    /// Author native specification documents.
    #[command(display_order = grouped_help::AUTHORING)]
    Spec(SpecArgs),

    /// Generate the package's carried traceability map (V5-PACKAGE-MAP §2.2).
    /// Reads the package's `vibe.toml` (for its `(group, name)` coordinate) and
    /// `specmap.toml` (its scan policy; presence is the opt-in), and writes the
    /// map — built fresh with the same engine `vibe explain` uses — minted under
    /// the coordinate `spec://<group>/<name>/…` (globally unique, where the
    /// local `specmap.toml` nickname is not), so a consumer can query an
    /// installed package without rebuilding. A package without a `specmap.toml`
    /// is left untouched. Read-only to the tree outside the one map file.
    #[command(display_order = grouped_help::PLUMBING)]
    Specmap(SpecmapArgs),

    /// Traceability queries over the project's specmap (PROP-014 §2.6) —
    /// a delegating alias: arguments pass through verbatim to the
    /// installed `rust-ai-native trace` (the engine ships with the
    /// discipline stack and versions with the project, not with vibe).
    /// Example: `vibe trace explain "spec://<ns>/<doc>#<anchor>"`.
    #[command(trailing_var_arg = true, allow_hyphen_values = true)]
    #[command(display_order = grouped_help::PLUMBING)]
    Trace {
        /// Arguments handed to `rust-ai-native trace` unchanged.
        args: Vec<String>,
    },

    /// Print the runtime variable context — the values vibevm actually uses
    /// (derived from the running binary's location) versus the environment,
    /// so scripts can reconcile a stale `$VIBEVM_HOME` (PROP-019 §2.14).
    /// Modes: `vibe vars`, `vibe vars diff`, `vibe vars full`,
    /// `vibe vars full diff`.
    #[command(display_order = grouped_help::PLUMBING)]
    Vars(VarsArgs),

    /// Progress Control (PROP-043): scan/validate the inline `<status>`
    /// markup, render reports, and drive the actualization campaign
    /// (mirror, weave, rescan, resume).
    #[command(display_order = grouped_help::PLUMBING)]
    Progress(ProgressArgs),

    /// Explicitly initialize, or read-only report, the personal user project
    /// the settings root holds (PROP-074). Usable outside any repository; the
    /// existing settings authority selects the root.
    #[command(display_order = grouped_help::WORKSPACES)]
    User(UserArgs),

    /// Print what this vibe supports — version, commit, platform, every command with its flags, every report format with its epoch and the named features — as one `vibe-capabilities/1` document under `--json`. Needs no project, no network and no home.
    #[command(display_order = grouped_help::PLUMBING)]
    Capabilities,

    /// Print version information.
    #[command(display_order = grouped_help::PLUMBING)]
    Version,
}
