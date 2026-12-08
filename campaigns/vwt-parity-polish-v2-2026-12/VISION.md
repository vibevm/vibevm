# Phase 0 Vision — `vwt-parity-polish-v2-2026-12`

**Campaign:** `vwt-parity-polish-v2-2026-12`  
**Owner directive date:** 2026-12-08  
**Baseline commit:** `a4eddc4c8` on local `main` (post-Campaign 1 `vwt-reflink-vibedeps-2026-12`)  
**Compatibility posture:** 100% backwards-compatible with released `1.0.15`; prepares the product surface for `1.0.16` (no version bump in this campaign).  
**Process:** Process Neon (Phase 0 Vision → Mode 1 Audit & Product Freeze → Mode 2 Decompose & Gate F → Mode 3 Execution via Orca `vibevm-builder[-N]` with `claude-fable-5-2[1m]`).

---

## 1. Mission Statement

Campaign 1 delivered a rock-solid, cross-OS-verified `vibe-reflink` + `vibe-wt` (`vwt`) + stealth `vibe wt exec` foundation that already achieved ~71% functional parity with `max-sixty/worktrunk v0.83.0` while beating Worktrunk on zero-cost CoW `vibedeps`, deterministic slots, 7-agent stealth launches, and native Windows support.

Campaign 2 (`vwt-parity-polish-v2-2026-12`) turns `vwt` / `vibe wt` from *"a fast, disciplined engine"* into **the best cross-platform, multi-agent, 100 GB-monorepo worktree workstation in existence** — simultaneously closing every high-value Campaign 1 polish gap, fixing all 5 dogfooded VibeSDD UX paper-cuts, and achieving full Worktrunk parity **and beyond** (explicitly skipping Nushell, built-in LLM commit generation, the 1,700-line `[aliases]` DSL, and emoji marker plugin installers).

### The Three Real-World Workload Pressures Driving Every Design Decision

1. **Extreme Scale (100 GB+ monorepos, 1,500+ Claude Code worktrees, ~1 TB/hour Rust build artifact churn):**
   - `vwt list` MUST paint an instant skeleton in <50 ms, stream live progressive updates without freezing, explain *exactly* what is currently scanning/stalling, highlight disk hogs (`target/`, `node_modules/`, stale agent worktrees), and never spawn unbounded git processes or exhaust file descriptors.
   - `vwt copy-ignored` / `vibe-reflink` MUST use O(1) directory `clonefile(2)` on APFS, O(1) `FICLONE` / ReFS `FSCTL_DUPLICATE_EXTENTS_TO_FILE` on CoW volumes, and a **bounded parallel `COPY_POOL`** with background I/O priority and live byte/file progress on non-CoW filesystems (`ext4`, NTFS, cross-disk).
2. **Dual Audience — Humans in Interactive Terminals AND Autonomous AI Agents:**
   - For **humans**, `vwt` and `vibe wt` MUST feel as crisp, alive, and informative as `vibe install` (PROP-060): universal Unicode/ASCII pseudographics, smooth animations, spinners with elapsed time & throughput on every long operation, live progressive tables, and an interactive split-pane fuzzy picker (`vwt switch`).
   - For **agents & scripts**, a single explicit mode switch (e.g. `--plain` / `--agentic` / `--simple` — finalized in Mode 1 Decision Sheet — plus automatic degradation on non-TTY / `--json` / `NO_COLOR`) MUST disable every animation, spinner, alt-screen TUI, and decorative glyph, emitting deterministic, low-token, grep-safe output.
3. **Hostile Real-World Environments — IntelliJ IDEA, Orca, VS Code, `rust-analyzer`, and Windows File Locks:**
   - Worktree operations (`promote`, `relocate`, `remove --reap`, `merge`, deleted-CWD recovery) routinely collide with IDE indexing (`.idea/`, Gradle daemons), Orca workspace metadata/terminals, `rust-analyzer` file handles, and Windows `ERROR_SHARING_VIOLATION` (`os error 32`).
   - We MUST NOT blindly `rm -rf` or leave half-moved worktrees. Every destructive or path-mutating verb MUST use preflight holder/lock inspection, IDE/Orca-aware safety boundaries, atomic staging or reversible rollback journals, and explicit `--force` / `--reap` escalation semantics.

---

## 2. Full Scope Matrix (All Owner-Approved Pillars)

### Pillar A — Campaign 1 Polish & VibeSDD UX Fixes

| ID | Deliverable | Core Goal |
|---|---|---|
| **A1** | **Per-disk CAS & `--link-mode` in `vibe install` / `vibe reinstall`** | Wire `ensure_cas_entry` / `materialize_slot_from_cas` and `--link-mode <auto\|reflink\|hardlink\|copy\|symlink>` directly into ordinary `vibe install` and `vibe reinstall` (not only `vibe wt init`). Respect `vibe-install`'s strict-zero `fs-guard` invariant. |
| **A2** | **APFS O(1) directory `clonefile(2)` fast path** | Wire existing `macos::clonefile_entry` at directory level in `vibe-reflink::link_tree` before `WalkDir`, falling back cleanly on `EXDEV`/`ENOTSUP`/`EEXIST` or exclude filters. |
| **A3** | **Per-slot partial-lock donor hydration in `vibe wt init`** | Compare `vibe.lock` per package `(group, name, version, content_hash)` so changing 1 of 20 packages still clones the other 19 instantaneously from donor/CAS. |
| **A4** | **Fix `vwt --help` doctest leak** | Add `long_about = None` on `WtCli` and subcommands in `crates/vibe-wt/src/cli.rs` so Rustdoc examples never leak into `--help`. |
| **A5** | **Unified `vibe_reflink::is_symlink_or_junction(&Metadata)`** | Single cross-OS reparse-point/symlink detector (`FILE_ATTRIBUTE_REPARSE_POINT` on Windows + `is_symlink()` on Unix) used across `vibe-wt`, `vibe-workspace`, `vibe-cli` (`wt.rs`, `clean.rs`, `prune.rs`). |
| **A6** | **5 VibeSDD UX Fixes** | (1) Compact `vibe workflow diagnose` by default (≤5 KB; move 149 KB `import_preview` behind `--include-import-preview`) + add `vibe workflow list`; (2) `vibe units` prints human diagnostics with exact `file:line` & keeps valid docs when 1 file fails; (3) `vibe change op add-doc` & `vibe change op drop`, validate `--parent` + `fold-would-reformat` in `vibe change check`, detect untouched placeholder stubs in `non-empty-artifact`; (4) `cargo xtask specmap --check` recognizes open change `delta.toml` anchors (`--with-change` / `pending-fold`); (5) shorten first-line doc comments on `vibe-cli` global options, show `[open]`/`[closed]` in `vibe change list`, and report `already closed` in `vibe process status`. |

---

### Pillar B — Worktrunk Parity & Beyond ("Better Than Worktrunk" Architecture)

#### B2. Gorgeous Rich CLI UX + Deterministic Agent Mode (`vwt` & `vibe wt`)
- **Shared terminal presentation engine** inside `vibe-wt` (reusing already-locked `console` + `indicatif` — keeping `vibe-wt` standalone with ZERO VibeVM crate deps, while visually harmonizing with `vibe install`'s PROP-060 aesthetic!).
- **Capabilities:**
  - Universal capability detection: Unicode box-drawing/spinners/sparklines/bars (`╭─╮`, `⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏`, `█▓▒░`) with automatic crisp ASCII fallback (`+-+`, `|/-\\`, `=#-.`) on legacy terminals / `TERM=dumb` / non-UTF8 Windows consoles.
  - Multi-stage animated spinners & progress bars on every long-running verb: `copy-ignored` (files + bytes/sec + CoW vs parallel copy breakdown), `list` (live scan counter + stall explainer), `remove` / `prune` / `--reap` (disk freed counter + active lock retries), `switch pr:N` (forge fetch + checkout + hydration), `merge` / `step rebase` / `step squash`, `hooks` (live step timer + background run status).
  - **Explicit Agent / Plain Mode:** Global CLI flag (exact name frozen in Decision Sheet, e.g. `--plain` with `--simple` / `--agentic` alias or canonical `--agentic` + `VWT_PLAIN=1` / `NO_COLOR`) that guarantees: zero ANSI escapes, zero spinners/cursor movement, zero interactive prompts (fails fast with actionable fix hint instead of hanging), stable single-line/TSV or `--json` machine output.

#### B3. Consent-Gated Shell RC Auto-Installer & Completions
- `vwt shell install [bash|zsh|fish|powershell]` and `vwt shell uninstall`:
  - **Never silently mutates user RC files.**
  - Interactive TTY: displays exact target RC file path and unified diff preview, asks explicit `[y/N]` confirmation via `dialoguer`.
  - Non-interactive / CI: refuses to write unless explicit `--yes` / `--apply` is passed (supports `--dry-run` to preview the exact diff).
  - Managed fenced marker block (`# >>> vwt shell init >>>` ... `# <<< vwt shell init <<<`) so install is idempotent and `uninstall` cleanly removes only our block without touching surrounding user config.
  - Dynamic tab completions (branches, worktrees, slots, `pr:`/`mr:` hints, subcommands) wired cleanly alongside the `cd` wrapper.
  - **Nushell explicitly out of scope** (owner directive #10).

#### B4. Dual Template Engine: Fast Native Tokens + Sandboxed `minijinja` (Better Than Worktrunk)
How we beat Worktrunk's MiniJinja implementation:
1. **Zero-cost fast path + full MiniJinja power:** Simple strings without `{{` / `{%` / `{#` run our existing zero-allocation fast-token interpolator (`{repo}`, `{branch}`, `{branch_slug}`, `{slot}`, `{worktree_path}`, `{default_branch}`, `{port_offset}`). As soon as Jinja syntax is present, we evaluate through a **strict, sandboxed `minijinja::Environment`** with `UndefinedBehavior::Strict`!
2. **Richer built-in context & filters:** Expose EVERY Worktrunk-compatible variable (`repo`, `branch`, `worktree_path`, `default_branch`, `primary_worktree_path`, `commit`, `short_commit`, `upstream`, `vars.*`) **PLUS** VibeWT-exclusive first-class variables (`slot`, `port_offset`, `link_mode`, `agent`, `repo_root`, `git_common_dir`) and practical filters (`sanitize`, `sanitize_db`, `hash_port`, `slug`, `relpath`, `shell_quote`).
3. **Actionable diagnostics & dry-run inspector:** Worktrunk fails obscurely on typos; we attach exact template source (`user config` vs `project .vwt.toml` + key path + line/col span) and list available variables on `UndefinedError`, PLUS provide **`vwt eval <template>`** (or `vwt config eval`) so users can test hook/path templates interactively with `--branch` / `--slot` before running a single hook!
4. **Security boundary:** Strict recursion/fuel limits, zero filesystem/network/env-dumping functions in templates (only explicit allowlisted `env("SAFE_VAR")` or `[vars]`?), and project `.vwt.toml` hooks remain gated by our existing SHA-256 `ApprovedHookPlan`!

#### B5. Detached Background Hook Runner (`run-pipeline`) (Better Than Worktrunk)
How we beat Worktrunk's fire-and-forget background hooks:
1. **Structured Run Ledger (`.git/vwt/hooks/runs/<run-id>/`):** Instead of opaque detached child processes dumping into unindexed log files, every background pipeline gets a compact JSON status manifest (`status.json`: run_id, worktree, phase, started_at, pid/pgid, per-command exit code, duration_ms, log_path, state = `running|succeeded|failed|cancelled|orphaned`).
2. **First-class observability & control:**
   - `vwt hooks status` / `vwt hooks logs [run-id] [--follow]` — see what background hooks are running right now across worktrees, tail logs cleanly, inspect failures without digging in `.git/`.
   - `vwt hooks cancel <run-id>` — clean cross-platform process-group termination (Unix `setpgid` + `killpg`; Windows Job Object / `taskkill /T` fallback) so killing a hung `cargo build` or `npm install` hook does not leak grandchildren!
   - `vwt list` integrates a subtle live hook badge (`⚙ running 12s` / `✗ hook failed`) so you immediately know why a worktree is busy.
3. **Zero-race approval & concurrency hygiene:** Project hooks are verified against `ApprovedHookPlan` *before* spawning the detached runner; runner validates its own plan digest on startup; lock-free bounded log rotation prevents gigabyte log leaks across 1,500 worktrees; `--foreground` / `--wait` lets CI or agents wait deterministically.

#### B6. Parallel Non-CoW File Copier + APFS Directory `clonefile`
- Inside `vibe-reflink`:
  - **APFS fast path (macOS):** attempt O(1) directory `clonefile(2)` first when no per-file filter excludes children; drop to recursive tree walk only on `EXDEV`/`ENOTSUP` or filtered trees.
  - **Bounded `COPY_POOL` for non-CoW fallback (`ext4`, NTFS, cross-disk):** multi-threaded worker pool (default `min(available_parallelism, 8)`, configurable) with **background I/O priority** (`ioprio_set` idle/best-effort on Linux, `setiopolicy_np(IOPOL_UTILITY)` on macOS, `THREAD_MODE_BACKGROUND_BEGIN` on Windows — best-effort, never fails on restricted kernels) so copying a 10 GB `target/` or `node_modules/` doesn't starve your IDE or terminal!
  - **Streaming progress callback** (`Arc<dyn Fn(CopyProgress)>` or atomic counters: `files_done`, `files_total`, `bytes_done`, `bytes_total`, `reflinked`, `hardlinked`, `copied`) directly wired into `vwt copy-ignored`, `vwt create`, and `vibe install` progress bars!

#### B7. Interactive Fuzzy-Picker (`vwt switch` with no args) (Better Than Worktrunk)
How we beat Worktrunk's Unix-only `skim` picker:
1. **True cross-platform native TUI** built on our ALREADY-LOCKED `ratatui-core` + `ratatui-widgets` + `ratatui-crossterm` stack — works identically on **Linux, macOS, AND Windows Terminal** with zero external binary dependencies!
2. **Instant non-blocking load for 1,500+ worktrees:** Picker opens immediately with the cached worktree skeleton while background worker threads stream git status, diffstat, disk footprint, CI badge, and hook status into rows — zero multi-second freeze before you can type!
3. **Rich multi-tab split-pane preview:**
   - `[1] Overview` — branch, path, slot/port, link mode, disk footprint (`du`/cached), integration badge (`✓ merged` / `≡ same-tree` / `● dirty`), active hooks, linked PR/MR + CI status.
   - `[2] Diff` — live colorized `git diff --stat` + working-tree / branch diff preview (bounded & truncated safely for 100 GB repos!).
   - `[3] Log` — compact commit graph relative to default branch.
   - `[4] Locks / Processes` — shows if an IDE / agent / `rust-analyzer` / background hook is active inside that worktree!
4. **Power-user actions right inside the picker:**
   - Fuzzy filter by branch name, path, slot number, PR number, or status token (`dirty`, `merged`, `huge`, `stale`).
   - Quick keys: `Enter` switch, `Ctrl-N` create new worktree from query, `Ctrl-X` mark/delete/reap, `Ctrl-E` launch agent (`vibe wt exec`), `Tab` cycle preview pane, `Esc`/`q` abort cleanly.
   - Non-TTY or `--plain` mode: never enters raw mode; returns a crisp diagnostic listing how to pass an explicit target or `--json`.

#### B8. Forge PR/MR Shortcuts (`pr:N`, `mr:N`, URLs) — Including **GitVerse**!
- Unified pluggable `ForgeProvider` trait inside `vibe-wt` with automatic remote host detection + user config override (`[forge]` host → provider + `api_url` for self-hosted GitVerse Enterprise / GitLab / Gitea / GitHub Enterprise):
  1. **GitHub** (`github.com` + GHE): `gh` CLI primary (inherits user auth) + optional REST fallback (`GITHUB_TOKEN`). Recognizes `pr:123` and `https://<host>/<owner>/<repo>/pull/123`.
  2. **GitLab** (`gitlab.com` + self-hosted): `glab` CLI primary + optional REST fallback (`GITLAB_TOKEN`). Recognizes `mr:123` and `https://<host>/<ns>/<repo>/-/merge_requests/123`.
  3. **GitVerse (`gitverse.ru` + enterprise self-hosted):** **Native first-class Rust REST API client** (verified against live `gitverse.ru/docs/api` — GitVerse has no official `gh`-like CLI):
     - Base URL: `https://api.gitverse.ru` (configurable for self-hosted/corporate GitVerse).
     - Headers: `Authorization: Bearer <GITVERSE_TOKEN>` (with fallback to `git credential fill` or config token reference — NEVER echoing/logging secrets!), `Accept: application/vnd.gitverse.object+json;version=1` (and `version=latest` for Actions/Workflows).
     - PR URL parser: `https://gitverse.ru/{owner}/{repo}/pulls/{number}` (note plural `/pulls/`!) as well as `pr:N` and `mr:N` shorthand when the remote is GitVerse.
     - PR metadata endpoint: `GET /repos/{owner}/{repo}/pulls/{number}` and `GET /repos/{owner}/{repo}/pulls` (for branch → PR mapping in `vwt list`).
     - Git fetch strategy: try `git fetch <remote> refs/pull/<N>/head:refs/remotes/<remote>/pr/<N>` first; if the server hides `refs/pull/*`, resolve `head.ref` & `head.repo.clone_url` from the PR JSON and fetch cleanly with local tracking branch!
     - CI/Actions status: `GET /repos/{owner}/{repo}/actions/workflows/{workflow}/runs` (with graceful degradation if token lacks Actions scope or no workflows exist).
  4. **Gitea / Forgejo** (`tea` CLI or REST `GITEA_TOKEN`) & **Azure DevOps** (`az repos pr`) supported cleanly on the same trait.
- Works seamlessly in `vwt switch pr:42`, `vwt create mr:17`, `vwt switch https://gitverse.ru/org/repo/pulls/42`, and feeds PR/MR & CI columns in `vwt list`!

#### B9. Progressive TTY Rendering, 8 Disk SHA Caches, CI Column, `statusline` & 100 GB / 1,500-Worktree Scale UX
Designed specifically for the owner's real workload (**100 GB+ monorepos, 1,500+ worktrees, 1 TB/hour Rust churn**):
1. **Instant Skeleton + Progressive Streaming (`vwt list`):**
   - Phase 0 (<50 ms): `git worktree list --porcelain` paints the complete table skeleton immediately with branch, path, slot, and cached badges.
   - Phase 1 (bounded parallel worker pool, default `min(cpus, 8)` — NEVER 1,500 simultaneous `git` children!): fills ahead/behind, dirty status, 6-tier integration badge, disk footprint (`target/` / total size when `--disk` or cached), PR/MR link, and CI status.
   - **Live Status Explainer Banner** at the bottom of the progressive TTY table: *"Scanning 412/1538 worktrees [8 workers] · active: git status on wt-claude-914 (3.2s) · cache hits: 390/412 · press Ctrl-C for partial results"* — so the user ALWAYS sees *why* something takes time and *which* huge worktree is stalling!
   - **Scale ergonomics:** `--limit N`, `--sort <recent|size|dirty|branch>`, `--stale <duration>` (e.g. `--stale 24h`), `--only-dirty`, `--only-merged`, and summary footer (`1,538 worktrees · 482 GB total · 412 GB in merged/stale candidates — run 'vwt prune --dry-run'`).
2. **8 Disk-Backed SHA-Keyed Caches** (under `<git-common-dir>/vwt/cache/`, atomic write-via-rename, bounded TTL + LRU eviction so caches themselves never bloat):
   1. `merge-tree-conflicts` (keyed by `(base_sha, head_sha)`)
   2. `is-ancestor` (keyed by `(head_sha, default_sha)`)
   3. `has-added-changes` (keyed by `(base_sha, head_sha)`)
   4. `same-tree` (keyed by `(base_tree_oid, head_tree_oid)`)
   5. `ahead-behind` (keyed by `(base_sha, head_sha)`)
   6. `diffstat` (keyed by `(base_sha, head_sha)`)
   7. `ci-status` (keyed by `(head_sha, remote)` with short TTL e.g. 60s + stale-while-revalidate!)
   8. `disk-usage` (keyed by `(worktree_path, mtime_fingerprint)` with TTL so we don't re-walk 100 GB `target/` dirs every second!)
3. **CI Column** (`● pass` / `◐ running` / `✗ fail` / `○ none` / `◌ offline`, gated behind `--ci` or config `list.ci = "auto"`, strictly non-blocking and rate-limit-safe).
4. **Compact `vwt statusline`** (designed for tmux, Starship, Powerlevel10k, Claude Code / Orca status bars): sub-20ms cache-first output showing branch, slot, dirty/ahead-behind, integration state, active hook count, CI dot, and optional disk alert (`⚠ target 18G`) — supports `--format <ansi|plain|json|tmux>`.

#### B11. Deleted-CWD Recovery (`recover`)
- Every `vwt` command begins with a fast CWD health check: if `std::env::current_dir()` fails with `ENOENT`/`ESTALE` (or Windows deleted directory error) because another agent/tab/IDE removed the current worktree while the user's shell was inside it:
  - Resolve the nearest surviving repository/primary worktree via `PWD` / `VWT_REPO_ROOT` / git metadata / ancestor traversal.
  - Print a crisp explanation (*"Current worktree directory no longer exists; recovering to primary worktree `<path>`"*) and emit the shell-wrapper `cd` directive automatically (or offer `vwt recover` explicitly) instead of crashing with `os error 2`!

#### B12. Standalone Atomic `step diff` / `step push` / `step rebase` / `step squash` (Better Than Worktrunk)
How we beat Worktrunk's `wt step`:
1. **Zero LLM bloat, 100% deterministic Git safety:** Every mutating `step` (`rebase`, `squash`, `push`) creates an automatic lightweight **recovery ref** (`refs/vwt/backup/<branch>/<timestamp>`) BEFORE mutating history and prints the exact 1-line `git reset --hard <ref>` undo command if anything aborts!
2. **Composable, dry-runnable, agent-friendly:** Every `step` verb supports `--dry-run`, `--json`, and `--plain`:
   - `vwt step diff [target]` — clean diff of the worktree against its base/default branch (`--stat`, `--files`, `--working-tree`, `--base <ref>`), respects huge-repo limits.
   - `vwt step rebase [target]` — atomic preflight (clean-tree or `--autostash`), conflict-safe rebase onto target with clear status & abort/continue guidance.
   - `vwt step squash [target] [-m <msg>]` — squashes branch commits cleanly onto merge-base (preserving/combining commit messages cleanly without calling an LLM; supports `--keep-message`, `-m`, `--edit`).
   - `vwt step push [target]` — atomic fast-forward / guarded push (`--force-with-lease` opt-in, never bare `--force` without explicit `--i-know-what-im-doing` / `--force-unsafe`), optional pre-push hook execution, refuses dirty tree unless `--allow-dirty`.

#### B13. Hardened `step promote`, `step relocate`, and `remove --reap` — Surviving IntelliJ IDEA, Orca, VS Code & `rust-analyzer`!
Why Worktrunk marked these *experimental* — and how we engineer them to be **production-grade**:
1. **The Real Enemies (IDE / Agent / OS Interference):**
   - **IntelliJ IDEA / JetBrains IDEs:** keep open file handles on `.idea/`, `.git/index.lock`, VFS caches, and Gradle/Maven daemons; rewriting a worktree path out from under IDEA corrupts open project views or fails with `EBUSY`/`ERROR_SHARING_VIOLATION`.
   - **Orca workspaces:** Orca registers worktrees in its own metadata/orchestration state, runs active agent terminals inside them, and expects worktree directory stability while a worker/terminal is attached.
   - **VS Code / `rust-analyzer` / `cargo` / `fsmonitor`:** hold open handles on `target/`, `.git/`, and source files; deleting or moving a worktree mid-build causes Windows Error 32 or zombie `rust-analyzer` processes eating 16 GB RAM.
2. **Our Production-Grade Architecture (`lock_guard` + `tether` + atomic journals):**
   - **Active-Holder Preflight Inspector (cross-OS, read-only, best-effort):**
     - Detects live lock markers: `.git/index.lock`, `target/.cargo-lock`, `.idea/` active workspace markers, Orca active-session markers (`ORCA_TERMINAL_HANDLE` / `.orca*` / registered sibling metadata), and active processes whose CWD or open files reside inside the target worktree (Linux `/proc/*/cwd` scan — fast, zero external deps; macOS `lsof` best-effort if present; Windows `RmGetList` / Restart Manager API via `windows-sys` or clear lock-retry diagnostics!).
     - Reports *human-readable blockers* before mutating: e.g. *"Blocked: 2 active processes inside `/data/wt/feat-x`: `rust-analyzer` (pid 41202), `idea` (pid 8911). Pass `--wait 10s`, close IDE, or use `--force`."*
   - **`vwt step promote [branch]` (swap a linked worktree's branch with the primary worktree cleanly):**
     - Never moves directories on disk (so IntelliJ IDEA / Orca paths stay 100% intact!!).
     - Instead, performs a **validated two-phase branch/HEAD exchange** (verifies clean state or explicit `--stash`, checks zero active `index.lock` / rebase-in-progress on BOTH worktrees, writes a reversible journal under `.git/vwt/journal/`, uses a temporary detached HEAD swap so Git never rejects "branch already checked out", and rolls back cleanly on any failure!).
   - **`vwt step relocate [worktree] [--to <path> | --reapply-template]`:**
     - Runs Active-Holder Preflight first (refuses if IntelliJ/Orca/processes hold the directory unless `--force`).
     - Executes `git worktree move` (or cross-device safe clone + `git worktree repair` + atomic old-path staging to `.git/vwt/trash/`) while updating slot registry, relative `.git` gitdir links, and checking for `.idea/` / Orca path references (emitting an explicit warning if IDE project files contain hardcoded old absolute paths!).
   - **`vwt remove --reap` / `vwt prune --reap`:**
     - Handles the 1 TB/hour Rust + 1,500-worktree reality cleanly:
       1. Stages worktree to `.git/vwt/trash/<id>` with Windows CWD release + bounded lock-contention backoff retry (reusing Campaign 1's proven `64b3ae7f0` fix!).
       2. Supports **deferred background reaping** (`--reap` immediately frees the branch/slot & moves directory to trash, then spawns a low-I/O-priority detached reaper to delete gigabyte `target/` trees without blocking the user's shell, with `vwt trash status` / `vwt trash empty`!).
       3. Also reaps **stale/orphaned trash entries & broken worktree admin records** (`git worktree prune` + orphaned `.git/vwt/trash/*` directories whose locks have since been released after an IDE was closed!).

---

## 3. Explicit Non-Goals (Keeping Scope Crisp)

- **Nushell (`nu`) shell integration:** explicitly skipped by owner (#10).
- **Built-in LLM commit/squash message generation:** explicitly rejected (agents own semantics).
- **1,700-line `[aliases]` template DSL:** explicitly rejected.
- **6 emoji status-marker plugin installers:** explicitly rejected.
- **Coordinated `1.0.16` version bump & `vibepacks` whitespace sweep:** deferred to the dedicated follow-on release wave after Campaign 2 lands.

---

## 4. Architecture & Invariant Constraints

1. **`crates/vibe-wt` standalone law:** MUST remain buildable and shippable as standalone `vwt` with ZERO dependencies on `vibe-*` crates other than `vibe-reflink` (and neutral `specmark`).
2. **Dependency discipline:** Prefer already-locked workspace crates (`console`, `indicatif`, `dialoguer`, `ratatui-core`, `ratatui-widgets`, `ratatui-crossterm`, `reqwest`, `url`, `chrono`, `regex`, `windows-sys`, `libc`). Only genuinely justified new crates (`minijinja`, Apache-2.0) may be proposed in Mode 1 Decision Sheet!
3. **Host discipline gates:** Every `src/**/*.rs` ≤ 600 lines; zero `.unwrap()`/`.expect()` in non-test `src/`; every `thiserror` `#[error(...)]` cites `spec://...` + fix hint; all ambient `std::env::var` in `vibe-wt` strictly confined to `crates/vibe-wt/src/env.rs`; `vibe-install` maintains strict-zero `fs-guard`; `conform` maintains zero new findings (baseline ≤ 151); every `pub` item in gated crates has a portable Windows+Unix compiled doctest.
4. **Cross-OS verification target:** All new features verified on local Linux (`x86_64` XFS/ext4), Windows (`ssh base`, NT 10.0.26300 NTFS), macOS Intel (`ssh flash`, APFS), and macOS ARM64 (`ssh wmac`, APFS).
