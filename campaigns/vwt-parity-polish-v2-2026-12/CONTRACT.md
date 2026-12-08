# Mode 2 Architecture Contract — `vwt-parity-polish-v2-2026-12`

**Baseline HEAD:** `a4eddc4c8` (`main`, local)  
**Product Freeze:** Locked 2026-12-08 ([DECISION-SHEET.md](audit/DECISION-SHEET.md))  
**Compatibility Posture:** 100% backwards-compatible with released `1.0.15` (`storage.toml`, `vibe.lock`, legacy `--json` envelopes, MCP tools, default synchronous hooks, existing `{repo}`/`{branch}`/`{slot}` path & hook tokens). No crate version bumps in this campaign.

---

## 1. Non-Negotiable Repository & Crate Invariants

1. **Standalone `vibe-wt` Law:** `crates/vibe-wt` MUST depend ONLY on `vibe-reflink` and neutral `specmark` among local workspace crates — ZERO other `vibe-*` dependencies.
2. **Cargo Feature Matrix on `crates/vibe-wt`:**
   - `default = ["tui", "jinja", "forge-http"]`
   - `tui = ["dep:console", "dep:indicatif", "dep:dialoguer", "dep:ratatui-core", "dep:ratatui-widgets", "dep:ratatui-crossterm"]`
   - `jinja = ["dep:minijinja"]`
   - `forge-http = ["dep:reqwest"]`
   - Workspace adds ONLY ONE new external crate: `minijinja = { version = "=3.1.0", default-features = false, features = ["builtins", "debug", "fuel", "json", "serde"] }` (Apache-2.0). All other crates (`console`, `indicatif`, `dialoguer`, `ratatui-*`, `reqwest`, `url`, `chrono`, `regex`, `libc`, `windows-sys`) are already locked in `Cargo.toml` / `Cargo.lock`.
   - BOTH default features AND `--no-default-features` MUST compile and pass tests cleanly; disabled features MUST emit actionable capability diagnostics rather than silent fallback.
3. **Code Hygiene & `conform.toml`:**
   - Every `src/**/*.rs` file strictly ≤ 600 physical lines.
   - Zero `.unwrap()` / `.expect()` in non-test `src/`.
   - Every `thiserror` `#[error(...)]` cites a valid `spec://...` URI + concrete fix hint.
   - Every ambient `std::env::var*` read in `vibe-wt` strictly confined to `crates/vibe-wt/src/env.rs` (`conform.toml:244-246`).
   - Every `pub` item in `vibe-reflink` and `vibe-wt` carries a portable Windows+Unix compiled doctest (`gated_pub_doctest`).
   - `vibe-install` keeps its strict `fs-guard` invariant (no new raw `std::fs` mutations; physical CAS lives in `vibe-workspace`).
   - `cargo xtask conform` maintains zero new findings (baseline ≤ 151).
   - `crates/vibe-cli/src/cli/mcp_inventory_tests.rs` passes with zero unclassified leaves and zero dead rules.

---

## 2. Sub-Contracts by Deliverable

### A1 — Per-Disk CAS & `--link-mode` in `vibe install` / `vibe reinstall`
- Add optional non-global `--link-mode <auto|reflink|hardlink|copy|symlink>` (`Option<CliLinkMode>`, no clap default) to `InstallArgs` and `ReinstallArgs`.
- Do NOT add unknown fields to `storage.toml` (`1.0.15` strict parser compatibility); resolve placement through the existing precedence chain: `CLI --link-mode > .vibe/settings.local.toml > project manifest > user linking config > package hardlink preference > auto`.
- Carry resolved placement policy from `vibe-cli` → `vibe-orchestrator` → `vibe-workspace` (`materialise_resolution_with_prepared` and forced `reinstall`). Plain non-force `reinstall` with explicit `--link-mode` emits a usage diagnostic directing to `--force` (never silently fetches).
- Inside `vibe-workspace`: branch into `ensure_cas_entry` / `materialize_slot_from_cas` **after** admission/integrity for eligible versioned immutable slots (never in-place, never `.git`, never overwriting an existing slot without workspace rollback/reconciliation; verify full slot record on CAS reuse; populate CAS outside the store lock using real workspace overlay/format context).

### A2 + A5 + B6 — `crates/vibe-reflink`
- **A5 (`is_symlink_or_junction`):** Export `pub fn is_symlink_or_junction(meta: &std::fs::Metadata) -> bool` (Windows: `meta.file_type().is_symlink() || (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)`; Unix: `meta.file_type().is_symlink()`). Document that `true` means *opaque / do not traverse*. Migrate `vibe-reflink`, `vibe-wt/src/ops_trash/nofollow.rs`, `vibe-workspace`, and `vibe-cli` production sites (preserving handle-bound checks in `safe_file.rs` and `slot_cow.rs` and checking links BEFORE `is_dir()`).
- **A2 (APFS Directory `clonefile`):** Insert crate-private `platform::try_clone_dir` between `tree.rs:73` and `:75` when destination is absent, mode is `Auto | Reflink`, and whole subtree is eligible. Fall back cleanly to tree walk on `EEXIST`, `EXDEV`, `ENOTSUP`/`EOPNOTSUPP`, `EINVAL`, `ENOSYS`, `EPERM`. Never pre-delete an existing destination; never walk cloned subtrees just for telemetry.
- **B6 (Parallel `COPY_POOL` + Background I/O Priority + Progress):** Keep existing `link_tree` / `LinkOptions` (`Copy`) 100% source-compatible. Add:
  - `pub struct TreeRun<'a> { pub concurrency: NonZeroUsize, pub background_io: bool, pub progress: Option<&'a dyn ProgressSink> }`
  - `pub trait ProgressSink: Send + Sync { fn update(&self, snapshot: CopyProgress); }`
  - `pub enum TreeCoverage { Complete, OpaqueSubtrees }`
  - `pub struct TreeSummary { pub known: CopyStats, pub cloned_trees: u64, pub coverage: TreeCoverage }`
  - `pub fn link_tree_with(src, dst, opts, cache, run: &TreeRun<'_>) -> Result<TreeSummary, LinkError>`
  - Zero-crate worker pool via `std::thread::scope` + bounded `sync_channel(2*N)` (default `min(available_parallelism, 8)`), parallelizing ONLY byte-copy jobs (`Copy` or `Auto` fallback) while keeping parent creation, symlink handling, and reverse directory-metadata restoration deterministic.
  - Best-effort per-worker background I/O priority: Linux `libc::syscall(SYS_ioprio_set, IOPRIO_WHO_PROCESS, 0, IOPRIO_PRIO_VALUE(BE, 7))`; macOS 3-arg `setiopolicy_np(IOPOL_TYPE_DISK, IOPOL_SCOPE_THREAD, IOPOL_UTILITY)`; Windows `SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN)` paired with `END`. Failures are non-fatal.

### A3 — Per-Slot Partial-Lock Donor Hydration (`vibe wt init` / `switch --create`)
- Replace raw `Option<Vec<u8>>` equality in `crates/vibe-cli/src/commands/wt.rs` with typed `vibe.lock` parsing for both target and donor.
- Index donor packages by `(group, name)` and drive hydration strictly from target lock rows; skip in-place packages first; match on `(version, content_hash, compatible materialization)`.
- Compute expected effective format + target overlay hash; reuse verified CAS entry first, else copy/CoW **only recorded verified payload** from donor into private staging (NEVER hardlink from a mutable donor!).
- Accumulate ALL missing/changed slots without aborting on first miss; emit structured counts + unresolved coordinates with `run vibe install` hint (zero unsolicited network fetch).

### A4 — `vwt --help` Doctest Leak Fix
- Add `long_about = None` inside `WtCli`'s `#[command(...)]` attribute (`crates/vibe-wt/src/cli.rs`).
- Add a `CommandFactory` tree-walk regression test covering both `vwt` and `vibe wt` (including hidden subcommands) asserting zero Rustdoc code fences (` ``` `) or `use clap::Parser` leak into `-h` or `--help`.

### A6 — 5 VibeSDD UX Fixes
1. **Compact `vibe workflow diagnose` + `vibe workflow list`:** Compact human `workflow diagnose` output to ≤5 KiB (summary counts, blockers, next command; `--include-import-preview` restores full); preserve full legacy `--json` and MCP `workflow_diagnose` payloads by default and add opt-in `--compact --json`. Add read-only `vibe workflow list` and classify it explicitly in `mcp_inventory_tests.rs`.
2. **`vibe units` partial-read & human diagnostics:** Return successfully parsed docs/units alongside per-file parser diagnostics (`file:line: code: reason; fix:` on stderr in human mode; populated `diagnostics` array in `--json`) while keeping fail-closed authority semantics unchanged for facts/pinning/folding.
3. **`vibe change op add-doc` / `drop`, `change check` preflight, placeholder gate:** Add native `add-doc` (staged virtual document creation in delta, zero baseline writes until `apply`) and `drop <op-id>` (safe removal of pending op + unreferenced payload under writer lock); validate `--parent` at author time and `fold-would-reformat` with first differing line inside `vibe change check`; detect untouched generated placeholder stubs in `non-empty-artifact`.
4. **`cargo xtask specmap --check --with-change <ID>`:** Developer-only overlay that runs dry-run fold of the named open native change to admit virtual post-fold own-unit anchors (reporting each as `pending-fold`), rejecting removed/typo/stale anchors and NEVER modifying canonical `package.specmap.json`.
5. **Concise global `-h`, `[open]`/`[closed]` in `change list`, honest `already closed` in `process status`:** Trim global flag first-line doc comments in `crates/vibe-cli/src/cli.rs` to ≤80 chars; render `[open]` / `[closed]` / `[unknown]` in `vibe change list` human view; report `already closed (closure.toml present)` in `vibe process status` when the requested change has a verified closure file.

### B2 — Rich PROP-060 Display Engine & `--plain` Agent Mode
- Private `crates/vibe-wt/src/display/` module resolving a single `DisplayPolicy` per invocation from `--plain` (hidden alias `--simple`, `VWT_PLAIN=1`), `--json`, `--quiet`, stream TTY states, `TERM`, and `NO_COLOR`.
- Rich human mode (stderr-only progress): matches `vibe install`'s PROP-060 visual grammar (`●/*`, `✓/+`, `✗/x`, `○/-`, `⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏` / `|/-\\` at 120 ms, bar width 16 `━╸ `, dim elapsed, blue/green/red/yellow ANSI roles, automatic ASCII fallback on `TERM=dumb`/legacy consoles).
- `--plain` / non-TTY / `--json` mode: zero ANSI escapes, zero spinners/cursor motion, zero interactive prompts (missing required input/consent fails fast with actionable error), sanitized control characters, deterministic output. Never conflates display mode with permission/consent.
- Host `vibe wt` forwards resolved `--plain`/`--json`/`--quiet`/`--offline` explicitly into `vibe-wt` with zero double spinners.

### B3 — Consent-Gated Shell RC Auto-Installer & Dynamic Completions (No Nushell)
- `vwt shell install|uninstall [bash|zsh|fish|powershell]` (`pwsh` accepted as synonym):
  - Targets: Bash `$HOME/.bashrc`; Zsh `${ZDOTDIR:-$HOME}/.zshrc`; Fish `${XDG_CONFIG_HOME:-$HOME/.config}/fish/{functions,completions}/vwt.fish`; PowerShell `$PROFILE.CurrentUserCurrentHost`.
  - Managed fenced block `# >>> vwt shell init >>>` ... `# <<< vwt shell init <<<`.
  - ALWAYS builds in-memory plan and previews exact path(s) + unified diff on stderr before asking interactive default-No confirmation (`dialoguer::Confirm`); non-interactive requires explicit **`--apply`** (strictly scoped to RC write — global `-y/--yes` hook consent MUST NEVER authorize persistent RC writes!); `--dry-run` previews without creating dirs/files/locks; refuses duplicate/malformed fences, unexpected symlinks/reparse targets, or concurrent preimage drift; preserves BOM/CRLF/permissions.
- Hidden `vwt internal complete --shell <s> --index <word> -- <argv...>` dynamic completer wired into Bash/Zsh/Fish/PowerShell adapters (subcommands, flags, `^`/`@`/`-`, branches, worktrees, slots, `pr:`/`mr:` hints; zero network/hooks/disk scans).

### B4 — Dual Template Engine (`minijinja =3.1.0` + Fast Tokens + `vwt eval`)
- Dispatch once on `{{`, `{%`, `{#`:
  - Absent → existing fast-token interpolator (`{repo}`, `{repo_path}`, `{branch}`, `{branch_sanitized}`, `{slot}`, `{worktree}`, `{target}`, `{port_offset}`) with byte-for-byte legacy compatibility.
  - Present → sandboxed `minijinja` (`UndefinedBehavior::Strict`, fuel = 50,000, max recursion = 32, max output = 64 KiB, zero loaders/ambient `env()`/subprocesses).
- Context: full Worktrunk variable set (`branch`, `worktree_path`, `worktree_name`, `commit`, `short_commit`, `upstream`, `repo`, `repo_path`, `owner`, `remote_repo`, `primary_worktree_path`, `default_branch`, `remote`, `remote_url`, `cwd`, `base`, `target`, `pr_number`, `pr_url`, `hook_type`, `hook_name`, `vars.*`) PLUS VibeWT first-class keys (`slot`, `port_offset`, `link_mode`, `agent`, `repo_root`, `git_common_dir`).
- Filters: Worktrunk parity (`sanitize`, `sanitize_db`, `sanitize_hash`, `hash`, `hash_port`, `dirname`, `basename`, `codename`, strict `tojson`) PLUS `slug`, `relpath`, `shell_quote`.
- Source-provenance diagnostics (config layer + key + span + available keys) and `vwt eval <template> [--branch ...] [--slot ...] [--context path|hook|text] [--json]`.
- Approval binding: changing template dialect or rendered command semantics invalidates prior approval.

### B5 — Detached Background Hook Runner (`run-pipeline`)
- Existing synchronous hooks remain default; eligible `post-*` phases may detach when configured (or `--background`), while `pre-*` veto gates stay blocking. `--foreground` runs attached; `--wait` waits on detached run.
- Structured Run Ledger under `<git-common-dir>/vwt/hooks/runs/<run-id>/status.json` (`queued|starting|running|cancelling|succeeded|failed|cancelled|orphaned`), atomic same-dir temp replace, per-worktree latest/active index for `vwt list` badges.
- Zero-race approval: parent freezes length-framed canonical plan digest over approved snapshot, passes immutable plan + expected digest via private stdin/control handle to hidden `vwt internal run-pipeline`, which verifies digest & repo identity before executing any step (never re-reads `.vwt.toml`).
- Bounded rotating logs (4 × 1 MiB segments/run, drained continuously to prevent pipe deadlock; repo cap 7d / 1,000 runs / 256 MiB).
- Commands: `vwt hooks status [run-id] [--json]`, `vwt hooks logs <run-id> [--follow]`, `vwt hooks cancel <run-id>` (Unix dedicated PGID `TERM→grace→KILL`; Windows owned Job Object with `KILL_ON_JOB_CLOSE`, never signaling reused PIDs from stale JSON!).

### B7 — Cross-Platform Interactive Fuzzy-Picker (`vwt switch` with no args)
- Change CLI `SwitchArgs.target` to `Option<String>` (keep domain `SwitchOptions.target: String`).
- Built on already-locked `ratatui-core` + `ratatui-widgets` + `ratatui-crossterm` (native Linux, macOS, AND Windows Terminal).
- Instant non-blocking skeleton draw; bounded 2–8 worker background enrichment prioritized by visible viewport; in-crate case-folded subsequence fuzzy scorer over branch, path, slot, PR, status tokens.
- 4 preview tabs (`[1] Overview`, `[2] Diff` [bounded, no textconv], `[3] Log`, `[4] Locks`); quick keys: `Enter` switch, `Ctrl-N` create, `Ctrl-X` mark+confirm safe remove, `Ctrl-E` host-injected `vibe wt exec` capability (instructional hint in standalone), `Tab`/`Shift-Tab`, `Esc`/`q`.
- Refuses raw mode on non-TTY / `--plain` / `--json` with actionable error; RAII terminal cleanup on panic/signal/exit.

### B8 — Forge PR/MR Shortcuts (`pr:N`, `mr:N`, URLs) Including **GitVerse**
- Pluggable `ForgeProvider` + injectable `HttpTransport` trait:
  - Embedded `vibe wt` injects `vibe-net`-backed transport (honoring corporate proxy, `[proxy] ca_file`, managed `px`, `--offline`).
  - Standalone `vwt` (`forge-http` default-on) uses `reqwest` blocking (`rustls-tls-native-roots` + standard proxy env), honoring `--offline` BEFORE any credential or network lookup.
- 5 Providers:
  1. **GitHub / GHE** (`gh` CLI primary + REST `GITHUB_TOKEN`, `pr:N`, `/owner/repo/pull/N`).
  2. **GitLab / self-hosted** (`glab` CLI primary + REST `GITLAB_TOKEN`, `mr:N`, `/<ns>/<repo>/-/merge_requests/N`).
  3. **GitVerse (`gitverse.ru` + configurable self-hosted `api_url`):** Native Rust REST client against `https://api.gitverse.ru` with `Authorization: Bearer <GITVERSE_TOKEN>` (non-`Debug` `SecretToken`, never in `WtEnv`), `Accept: application/vnd.gitverse.object+json;version=1` (`version=latest` for Actions), parsing `https://gitverse.ru/{owner}/{repo}/pulls/{number}` (plural `/pulls/`) as well as `pr:N`/`mr:N`. Endpoints: `GET /repos/{owner}/{repo}/pulls/{number}`, `GET /repos/{owner}/{repo}/pulls`, `GET /repos/{owner}/{repo}/actions/workflows/{workflow}/runs`. Git fetch attempts `refs/pull/N/head:refs/remotes/<remote>/pr/N` first, falling back to validated `head.repo.clone_url` + `refs/heads/<head.ref>` and verifying fetched OID.
  4. **Gitea / Forgejo** (`tea` CLI + REST `GITEA_TOKEN`, `pr:N`, `/owner/repo/pulls/N`).
  5. **Azure DevOps** (`az repos pr`, `pr:N`, `/_git/<repo>/pullrequest/N`).
- Security: strip bearer tokens on cross-origin redirects; forbid credential-bearing URLs; never leak tokens into error strings, logs, cache keys, or `--json`.

### B9 — Progressive TTY `list`, 8 Disk Caches, CI Column, `statusline` (1,500-Worktree / 100 GB Scale)
- **Set-Associative Atomic Cache:** `<git-common-dir>/vwt/cache/v1/{kind}/{bucket:02x}/{way:02}.json` (256 buckets × 8 ways × 8 families = **16,384 data files hard cap**, plus bounded 256-slot statusline table `<common>/vwt/cache/v1/statusline/{bucket:02x}.json` with full collision-checked key digest inside each slot, plus max 2 temp slots/bucket — total on-disk files strictly bounded under arbitrary worktree churn, zero per-put directory sweeps, atomic same-dir replace).
  - 8 Families: `merge-tree-conflicts`, `is-ancestor`, `has-added-changes`, `same-tree`, `ahead-behind`, `diffstat`, `ci-status` (60s jittered TTL + 10m stale display), `disk-usage` (15m TTL + 24h stale display, opt-in `--disk`).
- **Progressive TTY `vwt list`:** Immediate cached/skeleton first viewport frame; bounded worker pool (`min(cpu, 8)` local git, ≤2 remote per host, 1 disk walker/volume); coalesced ≤10 Hz redraws; **Live Status & Stall Explainer Banner** (`412/1538 rows · 8 busy · git status wt-914 3.2s · cache 390/412 · disk off`); scale controls `--limit N`, `--sort <branch|recent|size|dirty>`, `--stale <dur>`, `--only-dirty`, `--only-merged`, `--disk`, `--ci`. Legacy `--json` remains a single complete JSON document.
- **`vwt statusline --format <ansi|plain|json|tmux>`:** Routed BEFORE any Git-based startup discovery/recovery! Strictly **cache-only** single fixed-slot per-worktree snapshot read (0 git spawns, 0 HTTP, 0 `du`, 0 lock wait, 0 refresh spawn on miss; target warm p95 <20 ms; honest `unknown`/age on miss or hash-bucket collision; escapes tmux `#` and ANSI controls).

### B11 — Deleted-CWD Recovery (`recover`)
- Shared startup CWD resolver used by both `vwt` and `vibe wt` (before host CWD canonicalization!).
- On Unix `ENOENT`/`ESTALE` or Windows deleted-directory error: rank `VWT_SHELL_CWD`, `PWD`, `VWT_REPO_ROOT`, per-shell session hint, and slot registry; validate candidate via real Git common-dir & live checkout; emit single raw path to `VWT_DIRECTIVE_CD_FILE` + crisp stderr notice.
- Read/inspect/`vwt recover` recover seamlessly; mutating verbs (`remove`, `merge`, `step …`, `exec`) recover-and-stop rather than mutating the wrong worktree!

### B12 — Standalone Atomic `step diff` / `step rebase` / `step squash` / `step push` (+ `step publish`)
- Every mutating `step` creates an exclusive recovery ref `refs/vwt/backup/<encoded-branch>/<UTC-ts>-<id>` BEFORE modifying refs and supports `--dry-run`, `--json`, `--plain`, zero LLM calls.
- `vwt step diff [target]` (`--base`, `--stat`, `--files`, `--working-tree`, `--committed`, bounded stream, no backup).
- `vwt step rebase [target]` (clean tree + `--no-update-refs`, clear `--continue`/`--abort` guidance).
- `vwt step squash [target]` (deterministic oldest-first message join, `--keep-message`, `-m`, `--edit` interactive only; CAS source ref after backup; zero LLM).
- `vwt step push [target]` (**local fast-forward default** with backup & checked-out target safety) + explicit `--remote <name> [--to <branch>]` AND ergonomic alias `vwt step publish` for guarded remote push (`--force-with-lease=<full-ref>:<observed-old-oid>`, refuses dirty unless `--allow-dirty`, zero bare `--force`, never prints `reset --hard` as remote undo).

### B13 — Production-Grade `step promote`, `step relocate` (incl. Cross-Device), `remove --reap` & Opt-In `--kill-holders`
- **`lock_guard` Preflight Inspector:** Read-only, time-bounded holder inspection across Git locks/in-progress states, `target/.cargo-lock`, Orca/IDE markers, and OS probes (Linux `/proc/*/cwd` + bounded fds, macOS bounded `lsof`, Windows targeted Restart Manager `RmGetList` via cfg-scoped `windows-sys` `Win32_System_RestartManager` — NEVER `RmShutdown`). Reports `complete-for-probe | partial | unavailable`; `unknown` is NEVER treated as clearance; `--wait <dur>` retries within deadline.
- **`vwt step promote [branch]`:** Fsync'd journal under `<common>/vwt/journal/<id>` + backup refs; two-phase in-place branch/HEAD exchange (`detach B → switch A → switch B`); **zero directory moves on disk**, leaves `.idea/` & `target/` rooted in place, refuses ignored/tracked collisions and dirty trees cleanly, resumable/recoverable on crash.
- **`vwt step relocate [worktree] [--to <path> | --reapply-template]`:**
  - Same-volume clean unmanaged linked worktree: `lock_guard` preflight → journal → `git worktree move` → verify gitdir backlinks → CAS slot/registry update → warn on hardcoded paths in small IDE config files (never edits `.idea/` or Orca's private DB!).
  - **Cross-device (`EXDEV`) verified relocate (Frozen Decision 4C):** Quiesce source via `lock_guard` → stage full copy on destination volume via `vibe_reflink::link_tree_with` (`Copy` mode + progress bar, preserving ignored files & symlinks) → **path-keyed verification** (every file path, SHA-256 content digest, symlink target, permissions, AND source-drift recheck confirming source stayed unchanged) → atomic local publish on destination volume → `git worktree repair` + CAS slot/registry update → verify destination checkout healthy → move old source into an **old-volume** trash quarantine (NEVER deleting the only verified copy if any step fails; full crash-resumable journal!).
  - Orca-managed / externally-owned worktrees: detected cleanly and **refused even with `--force`** with clear manual handoff instructions (NEVER edits Orca's private DB and NEVER overrides external ownership!).
- **`vwt remove --reap` / `vwt trash status|empty`:**
  - `--reap` = deferred, low-I/O-priority, identity-verified background disposal of staged worktree trash & stale trash entries (single leased reaper per volume, ledger under `<common>/vwt/trash/ledger/`, resumable on sharing violations, never follows symlinks/junctions, never runs blind repo-wide `git worktree prune`).
  - **Explicit opt-in `--kill-holders` (Frozen Decision 4C):** Strictly opt-in (NEVER implied by `--reap` or `--force`!). Inspects active processes inside target via `lock_guard`, excludes self / parent shell / controlling TTY, verifies `(pid, start_time)` identity right before signaling, displays exact PIDs + process names and prompts interactive confirmation unless `--yes`, sends graceful `SIGTERM` → bounded grace → `SIGKILL` on Unix (or verified process-tree termination on Windows), then re-runs `lock_guard` before staging!
