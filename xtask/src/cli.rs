//! Clap CLI definitions for `cargo xtask`.

use std::path::PathBuf;

use clap::{Parser, Subcommand};

use crate::{bridge, dist, fs_guard, opencode_bases};

#[derive(Parser, Debug)]
#[command(
    name = "xtask",
    about = "vibevm project tooling — codegen, drift checks, build helpers"
)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub(crate) command: Cmd,
}

#[derive(Subcommand, Debug)]
pub(crate) enum Cmd {
    /// Author and verify zero-copy reference-backed bridge package inputs.
    Bridge {
        #[command(subcommand)]
        command: bridge::BridgeCommand,
    },

    /// Regenerate Rust types under each owning crate's `src/generated/`
    /// from JTD schemas under `schemas/`.
    Codegen,

    /// The prompt-base sync tool of PROP-076 `#SYS-SUPPLIED-BASE`, and the
    /// only thing that may write a set's `verified` flag.
    OpencodeBases(opencode_bases::OpencodeBasesArgs),

    /// Run `codegen`, then assert via `git diff --exit-code` that the
    /// generated tree matches what's checked in. CI runs this to catch
    /// schema drift.
    CheckCodegen,

    /// Regenerate the canonical `specmap.json` traceability index
    /// (PROP-014 §2.5).
    Specmap {
        /// Regenerate and byte-diff against the committed index instead
        /// of writing; non-zero exit on drift.
        #[arg(long)]
        check: bool,
        /// Validate citations against this open native change without publishing its anchors.
        #[arg(long, requires = "check", value_name = "ID")]
        with_change: Option<String>,
    },

    /// Run workspace tests via nextest and diff against the xfail-strict
    /// baseline (BROWNFIELD §4). Fails on newly-failing and on
    /// unexpectedly-passing-unpromoted.
    TestGate {
        /// Path to the baseline registry, repo-relative.
        #[arg(long, default_value = rust_ai_native_cli::DEFAULT_TESTS_BASELINE)]
        baseline: String,
    },

    /// List debt entries whose `touch:` tripwires fire on the current
    /// change set (worktree + staged + untracked; or `--base <rev>`).
    /// Warn-only: always exits 0.
    Tripwire {
        /// Diff against this revision (`<base>...HEAD`) instead of the
        /// working-tree change set.
        #[arg(long)]
        base: Option<String>,

        /// Path to the debt registry, repo-relative.
        #[arg(long, default_value = rust_ai_native_cli::DEFAULT_DEBT_REGISTRY)]
        debt: String,
    },

    /// The vibenvm differential conformance suite (PROP-075
    /// `#VIBENVM-SUITE`): the same command sequences run against the
    /// pinned upstream nvm-sh and against vibe's `vibenvm` shim, each in
    /// its own isolated home, shell and network namespace, from the same
    /// local mirror of Node release files, compared observation record by
    /// observation record. The suite's verdict is its exit code and this
    /// command exits with it: 0 conformant and completely covered, 1 a
    /// differential mismatch, 2 coverage incomplete, 3 a harness error.
    /// Linux only; `conformance/vibenvm/fetch-mirror.sh` populates the
    /// mirror once and is the only networked step.
    VibenvmConform {
        /// Run only the cases whose file name matches this glob.
        #[arg(long)]
        cases: Option<String>,

        /// Re-extract `inventory.json` from the pinned `nvm.sh` first.
        #[arg(long)]
        update_inventory: bool,
    },

    /// Traceability queries over the specmap (PROP-014 §2.6). Pilot
    /// home: promotion to `vibe trace` is a Phase 4 decision.
    Trace {
        #[command(subcommand)]
        cmd: TraceCmd,
    },

    /// The conformance engine gate (ENGINE-CONFORM §5; PLAYBOOK
    /// Phase 4). Replaces the Phase 3 `conform-lite` interim lints.
    Conform {
        #[command(subcommand)]
        cmd: ConformCmd,
    },

    /// Ratcheted no-follow `std::fs` CI guard over the security-sensitive
    /// crates. Enforces strict zero in `vibe-secrets` and `vibe-install`
    /// and prevents new or increased legacy `std::fs` calls in the
    /// remaining guarded crates.
    FsGuard {
        #[command(subcommand)]
        cmd: FsGuardCmd,
    },

    /// Scaffolded edit operations (discipline card scaffold-i-codemods,
    /// [E-hyp] pilot prototype): a recurring multi-file change offered
    /// as ONE parameterized, checked, atomic operation. The weakest
    /// agent tier should call these with the documented fixed
    /// parameter shapes only (free parameterization is the open R4
    /// question the pilot measures).
    Codemod {
        #[command(subcommand)]
        cmd: CodemodCmd,
    },

    /// The Class-E fast-loop checker, `cell-fast-loop-present`
    /// (discipline card scaffold-e-fast-loop, Band 3): every cell —
    /// a workspace crate today — builds and tests in isolation
    /// inside the per-cell budget. Test failures always fail the
    /// command; budget overruns warn unless `--enforce-budget`.
    FastLoop {
        /// Check a single cell (workspace member name) instead of all.
        #[arg(long)]
        cell: Option<String>,

        /// Per-cell first-signal budget, seconds (card default: 60).
        #[arg(long, default_value_t = 60)]
        budget: u64,

        /// Fail (non-zero exit) on budget overruns, not only on
        /// red tests. Off during Phase-1 remediation; the gate mode.
        #[arg(long)]
        enforce_budget: bool,
    },

    /// The Discipline health collector (the Sweep Playbook's
    /// fact-gatherer): advisory early-warning + coverage facts that sit
    /// above the binary conform/specmap gates — per-crate public-type
    /// doctest coverage, the file-length danger band, the pub-doctest
    /// drain/promotion backlog, and the deviation-debt census. Reuses the
    /// conform fact frontend so the numbers never drift from the gates.
    /// Deterministic given the tree; never fails the build (the gates do).
    Health {
        /// Where to write the JSON snapshot, repo-relative.
        #[arg(long, default_value = rust_ai_native_cli::DEFAULT_HEALTH_OUT)]
        out: String,

        /// Also probe whether every `mirrors.toml` target is in sync with
        /// local mainline. A network call — OFF by default, so the default
        /// run stays deterministic and offline.
        #[arg(long)]
        mirrors: bool,
    },

    /// The mechanical half of a Phase-B markup batch review (PROP-043).
    /// Checks scope containment, word-stream preservation, the gate delta
    /// against the brief's predictions, the closed vocabulary, anchor
    /// collisions, encoding and markers-in-fences; surfaces every
    /// `@unknown` and every ruling-30 candidate. It judges nothing, and
    /// prints what it did not check.
    BatchReview {
        /// Commit the batch started from (default: HEAD).
        #[arg(long, default_value = "HEAD")]
        base: String,
        /// Review a landed batch at this commit instead of the worktree.
        #[arg(long)]
        commit: Option<String>,
        /// Output of `vibe progress check --exhaustive`.
        #[arg(long)]
        gate_log: Option<PathBuf>,
        /// File listing the batch's declared paths.
        #[arg(long)]
        scope: Option<PathBuf>,
        /// Predicted residual unmarked units inside the batch.
        #[arg(long)]
        expect_unmarked: Option<usize>,
        /// File listing paths allowed to carry residual unmarked units.
        #[arg(long)]
        expect_residual: Option<PathBuf>,
        /// Predicted corpus-wide unmarked total after the batch.
        #[arg(long)]
        expect_total: Option<usize>,
        /// Campaign zone (e.g. `campaigns/packages-2026-09`). Enables C11,
        /// the check that every task file has an index row and every row
        /// names a task that exists.
        #[arg(long)]
        campaign: Option<PathBuf>,
        /// Replay landed batches out of git history.
        #[arg(long)]
        selftest: bool,
    },

    /// Mirror the authored neutral engine crates
    /// (flow:org.vibevm.ai-native/core-ai-native) into every stack's
    /// `crates/vendor/` per `sync-engines.toml` (DEFERRALS-CLOSEOUT D1).
    /// `--check` byte-compares instead of writing and exits non-zero on
    /// drift; self-check runs it, so a vendored copy can never diverge
    /// from the authored engine silently.
    SyncEngines {
        /// Compare instead of mirroring; non-zero exit on any drift.
        #[arg(long)]
        check: bool,
    },

    /// Build the documentation reader's shell from the web package and
    /// put it where a release build of `vibe` compiles it in (PROP-057
    /// `##SHELL-XTASK-EMBED`). Runs `pnpm build:embedded`, copies the
    /// route template and the served statics into
    /// `crates/vibe-doc-shell/shell/` (gitignored), writes the shell's
    /// index and re-pins `doc-shell.lock`.
    EmbedDocShell {
        /// Embed the output already in the package instead of building
        /// it again — for a second run on an unchanged tree, and for a
        /// machine where the build has just been done by hand.
        #[arg(long)]
        no_build: bool,
    },

    /// Build, inspect and publish the four native vibevm distribution bundles.
    Dist {
        #[command(subcommand)]
        command: dist::DistCommand,
    },

    /// Fan the local mainline out to every target in `mirrors.toml`
    /// (the benevolent-dictator / hub-and-spoke mirror model, no primary):
    /// push every configured branch + tags to every `push` target, fast-forward-only and
    /// never `--force`. `--check` verifies sync without pushing; `--from
    /// <name>` fast-forwards local mainline to a host's accepted-PR merge
    /// before fanning out. Auth is the maintainer's per-host SSH keys.
    Mirror {
        /// Verify every target is in sync with local mainline; push nothing.
        #[arg(long)]
        check: bool,

        /// Before fanning out, fast-forward local `main` to this target's
        /// `main` (a PR accepted/merged via that host's web UI).
        #[arg(long)]
        from: Option<String>,

        /// Owner-authorized exact full ref to replace through per-target leases.
        #[arg(long)]
        rewrite_ref: Option<String>,

        /// Local revision whose exact commit should replace --rewrite-ref.
        #[arg(long, requires = "rewrite_ref")]
        source: Option<String>,

        /// Expected remote ref per target: TARGET=OID|absent (repeat once per push target).
        #[arg(long = "lease", requires = "rewrite_ref")]
        leases: Vec<String>,
    },

    /// Prove a vibe-index data directory's catalog is byte-identical to
    /// the projection of its journal (PROP-044 §3 — the journal is the
    /// truth, the catalog a projection that can be torn down and
    /// rebuilt at any moment). Rebuilds the projection into a scratch
    /// directory from the journal ALONE — the catalog on disk is never
    /// an input, not even its clock — and byte-compares the writer's
    /// surface (`repomd.json`, `primary.jsonl[.gz]`, `by-name/`,
    /// `by-cap/`, `by-purl/`). `state/` is the host's runtime state,
    /// not a projection, and never counts. Non-zero exit on any drift.
    /// No repair mode — this verb ships the proof only.
    Rebuild {
        /// Byte-compare the rebuilt projection against the catalog on
        /// disk; non-zero exit on any drift.
        #[arg(long)]
        check: bool,

        /// The data directory to check — holds the journal under
        /// `state/journal/` and the catalog files beside it.
        data_dir: PathBuf,
    },

    /// The epoch verdict over the golden corpora (PROP-044 §4.7
    /// `##M-BREAK-WINDOW` — the gate does not forbid breaks, it makes
    /// an *unannounced* break impossible). For every
    /// `formats/REGISTRY.toml` record whose `corpus` is not `"none"`,
    /// re-proves the corpus is the byte-exact projection of its journal
    /// (the `rebuild` projector, reused — one projector, one truth),
    /// then asks git whether the corpus bytes shifted vs the commit
    /// (`git diff --exit-code --name-only -- formats/corpora/`, the
    /// `check-codegen` form), and reads the verdict regime out of
    /// `formats/EPOCHS.toml` via `Epochs::load`. Pre-publication
    /// (`public = false`) a shift is green but REPORTED — a break note
    /// is optional until the owner declares the first public
    /// presentation (D13). A closed window rejects changes under
    /// `schemas/**` and `formats/**` outright. An open public window
    /// demands a fresh break note under `formats/breaks/NNN.md` — one
    /// git sees as added in this change (untracked or staged-add in
    /// `git status --porcelain`), so an old note can never be credited.
    /// Non-zero exit on every red verdict.
    WireDiff,
}

#[derive(Subcommand, Debug)]
pub(crate) enum CodemodCmd {
    /// Add a new cell to a crate: the module file with its `#[cell]`
    /// manifest + REQ edge, the `pub mod` registration in lib.rs
    /// (alphabetical), and a smoke test referencing the cell (so
    /// `cell-has-oracle` is satisfied from birth). All-or-nothing:
    /// files are written together and rolled back if the post-check
    /// (`cargo check -p <crate>`) fails.
    ///
    /// Fixed-parameter example (the weakest-tier invocation shape):
    ///   cargo xtask codemod add-cell --crate-dir crates/vibe-resolver \
    ///     --cell sat --seam DepSolver --variant sat \
    ///     --spec-uri "spec://org.vibevm.core/vibevm/modules/vibe-resolver/PROP-003#solver-upgrade"
    AddCell {
        /// Crate directory, repo-relative (e.g. crates/vibe-resolver).
        #[arg(long)]
        crate_dir: String,

        /// Cell module name, snake_case (e.g. `sat`).
        #[arg(long)]
        cell: String,

        /// The seam trait the cell will implement (manifest metadata).
        #[arg(long)]
        seam: String,

        /// The cell's variant label in the `#[cell]` manifest.
        #[arg(long)]
        variant: String,

        /// The spec:// unit the cell implements — required, because a
        /// cell without a REQ edge is an orphan the ratchet rejects
        /// (A1 by construction, not by follow-up).
        #[arg(long)]
        spec_uri: String,
    },
}

#[derive(Subcommand, Debug)]
pub(crate) enum ConformCmd {
    /// Extract facts (incremental, content-addressed), run the rules,
    /// emit SARIF, and gate new findings against the ratchet baseline.
    Check {
        /// Path to the frozen-findings baseline, repo-relative.
        #[arg(long, default_value = "conform-baseline.json")]
        baseline: String,

        /// Report findings only under this repo-relative path prefix
        /// (facts are still extracted workspace-wide — B5).
        #[arg(long)]
        scope: Option<String>,
    },
    /// Rewrite the baseline to the current finding set (sorted
    /// fingerprints). Legal uses: freezing a NEW rule's pre-existing
    /// findings when it first lands, and re-freezing after work that
    /// shrank the set — verify with `git diff` that the file only
    /// shrinks outside a new-rule landing.
    Freeze {
        /// Path to the baseline to rewrite, repo-relative.
        #[arg(long, default_value = "conform-baseline.json")]
        baseline: String,
    },
}

#[derive(Subcommand, Debug)]
pub(crate) enum FsGuardCmd {
    /// Check guarded crates against the ratcheted `std::fs` baseline.
    Check {
        /// Path to the ratcheted baseline, repo-relative.
        #[arg(long, default_value = fs_guard::DEFAULT_BASELINE)]
        baseline: String,

        /// Restrict checking to guarded files changed in `<base>...HEAD`.
        #[arg(long)]
        diff: Option<String>,
    },
    /// Freeze the current production `std::fs` counts into the baseline.
    Freeze {
        /// Path to the baseline to rewrite, repo-relative.
        #[arg(long, default_value = fs_guard::DEFAULT_BASELINE)]
        baseline: String,
    },
}

#[derive(Subcommand, Debug)]
pub(crate) enum TraceCmd {
    /// Render the traceability subgraph around a code symbol or a
    /// `spec://` URI.
    Explain {
        /// A module-qualified symbol (exact or unique suffix), or a
        /// `spec://` unit URI.
        target: String,

        /// Deterministic structured text rendering (the default).
        #[arg(long)]
        text: bool,

        /// Raw subgraph as JSON (agent-friendly).
        #[arg(long, conflicts_with = "text")]
        json: bool,

        /// Prose render through the local ledger (LEDGER §6 query
        /// kind 2): template producer, epoch-keyed cache under
        /// `.ledger/`, provenance line on every render.
        #[arg(long, conflicts_with_all = ["text", "json"])]
        prose: bool,
    },
}
