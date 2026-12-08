##subagent-quiet-clause

# Entry VWT2-08 — `lock_guard`, Journaled `promote`, Same+Cross-Device `relocate`, `--reap` & Opt-In `--kill-holders` (B13 + A5)

**Wave:** W3 (depends on W1 `VWT2-01`, `VWT2-03` & W2 `VWT2-07`)  
**Branch:** `vwt2/VWT2-08`  
**Owned Write Surface (strict):**
- `crates/vibe-wt/src/lock_guard/**`
- `crates/vibe-wt/src/ops_promote/**` (`ops_promote/mod.rs` already stubbed by `VWT2-03`!)
- `crates/vibe-wt/src/ops_relocate/**` (`ops_relocate/mod.rs` already stubbed by `VWT2-03`!)
- `crates/vibe-wt/src/ops_remove.rs`, `crates/vibe-wt/src/ops_remove/**`
- `crates/vibe-wt/src/ops_trash.rs`, `crates/vibe-wt/src/ops_trash/**`
- Unit/integration tests under `crates/vibe-wt/tests/promote_relocate_reap.rs`

## Files to Read
1. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/CONTRACT.md` (§1, §2 A5/B13)
2. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/audit/raw/scout-3-scale-forges-vibesdd.md` (§B13)
3. `/data/git/vibevm/campaigns/vwt-parity-polish-v2-2026-12/audit/raw/cold-skeptic.md` (§3)
4. `crates/vibe-wt/src/{ops_remove.rs,ops_remove/**,ops_trash.rs,ops_trash/**,git/mod.rs,slots.rs,step/backup.rs,env.rs,display/**}`
5. `crates/vibe-reflink/src/lib.rs` (`is_symlink_or_junction`, `link_tree_with`)

## Deliverables
1. **A5 (`ops_trash` migration):** Replace `crates/vibe-wt/src/ops_trash/nofollow.rs`'s duplicate reparse check with `vibe_reflink::is_symlink_or_junction`.
2. **`lock_guard` Read-Only Active-Holder Preflight Inspector (`crates/vibe-wt/src/lock_guard/{mod,probe_unix,probe_windows,kill}.rs`):**
   - Inspects Git lock/in-progress states (`index.lock`, rebase/merge/bisect), `target/.cargo-lock`, Orca/IDE markers (never treating `.idea/` alone as a live lock; never probing/editing Orca's private SQLite DB!), and OS process holders:
     - Linux: bounded single pass over `/proc/*/cwd` + targeted fd check, capturing `(pid, start_time_ticks, comm, evidence)`.
     - macOS: time-bounded `lsof` on CWD + known lock files (NEVER recursive `+D` on 100 GB trees!).
     - Windows: short Restart Manager session (`RmStartSession` / `RmRegisterResources` on concrete files / `RmGetList` / `RmEndSession` via cfg-scoped `windows-sys` `Win32_System_RestartManager`, NEVER `RmShutdown`!).
   - Reports explicit scan coverage (`CompleteForProbe | Partial | Unavailable`), `hard_blockers`, `weak_markers`, and concrete remediation; `--wait <dur>` retries within deadline; `Unknown` is NEVER clearance to destroy!
   - **Explicit opt-in `--kill-holders` (Frozen Decision 4C):** Strictly opt-in (NEVER implied by `--reap` or `--force`!). Filters out self, parent shell, and controlling TTY; verifies `(pid, start_time)` identity right before signaling; prints exact PIDs + command names and requires interactive confirmation unless `--yes` (fails fast in `--plain` without `--yes`); Unix `SIGTERM → grace → SIGKILL`, Windows verified process termination; re-runs `lock_guard` before proceeding!
3. **Journaled In-Place `step promote` (`ops_promote.rs`):**
   - Fsync'd journal under `<git-common-dir>/vwt/journal/<id>.json` + backup refs for both branches BEFORE mutating.
   - Preflights BOTH worktrees (clean tree, zero Git locks/in-progress ops, zero ignored/tracked path collisions — leaves `.idea/` and `target/` rooted in place, NEVER moves ignored trees across projects!).
   - Two-phase branch/HEAD exchange (`detach B → switch A → switch B`), zero directory moves on disk, verifiable & crash-resumable (`--dry-run`, `--json`).
4. **Same-Volume & Cross-Device `step relocate` (`ops_relocate.rs`):**
   - Supports `--to <path>` and `--reapply-template`, `--dry-run`, `--json`, `--wait`, `--force`.
   - Runs `lock_guard` first; detects Orca-managed / externally-owned worktrees and **refuses them EVEN with `--force`** with clear manual handoff instructions (Frozen Decision 4C: NEVER edit Orca's private DB and NEVER override external ownership with `--force`!).
   - **Same-volume path:** journal → `git worktree move` → verify gitdir backlinks → CAS slot/registry update → warn on hardcoded old paths inside small known IDE files (never rewrites IDE configs!).
   - **Cross-device (`EXDEV`) verified path (Frozen Decision 4C):** quiesce source via `lock_guard` → stage full copy on destination volume via `vibe_reflink::link_tree_with` (`Copy` mode + progress!) preserving ignored files & symlinks → **path-keyed verification** (every file path, SHA-256 content digest, symlink target, permissions, AND source-drift recheck confirming source stayed unchanged!) → atomic destination publish → `git worktree repair` + CAS slot/registry update → verify destination checkout healthy → quarantine old source into an **old-volume** trash directory (NEVER deleting the only verified copy if any step fails; journaled & crash-safe! Add fault-injection tests for content mismatch, mid-copy source drift, and repair failure proving original survives!).
5. **`remove --reap` & `vwt trash status|empty` (`ops_remove.rs`, `ops_trash.rs`):**
   - `--reap` = deferred low-I/O-priority verified trash disposal (single leased reaper per volume, ledger under `<common>/vwt/trash/ledger/`, phases `staged|ready|draining|blocked|done`, resumable on Windows sharing violations, never follows symlinks/junctions, never runs blind repo-wide `git worktree prune`).
   - `vwt trash status [--json]` reads ledger read-only; `vwt trash empty [--wait] [--dry-run]` drains only evidenced trash entries and reports logical deleted bytes separately from observed free-space delta.

## Mandatory Gates & Constraints
- Every `src/**/*.rs` ≤ 600 lines; zero `.unwrap()`/`.expect()` in non-test `src/`; every `pub` item has a portable compiled doctest; zero `std::env::var` outside `env.rs`; include `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");` at the top of every new `crates/vibe-wt/src/**/*.rs` file so `specmap` finds zero orphans!
- Run: `rustfmt --edition 2024 --check <touched files>`, `cargo test -p vibe-wt` AND `cargo test -p vibe-wt --no-default-features`, `cargo xtask fs-guard`, `cargo xtask conform`. (Skip `specmap`.)
- Commit cleanly on `vwt2/VWT2-08` (zero `Co-authored-by`, do NOT push) and report via `orca orchestration worker-done`.
