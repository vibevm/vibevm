##subagent-quiet-clause

You are the bounded Mode 3 Fix Executor for **Windows real-hardware probe findings** in `crates/vibe-wt` and `crates/vibe-reflink` working inside `/data/orca/workspaces/vibevm/vibevm-builder-9` (branch `vwt/win-fix`, cleanly synced to `main` `df0bec13c`).

**PARALLELISM NOTE:** `VWT-07b` is running concurrently on `vibevm-builder-8` touching ONLY `crates/vibe-cli/**`. Your Owned Write Area is ONLY `crates/vibe-wt/**` and `crates/vibe-reflink/tests/integration.rs` — 100% disjoint!

Follow `##subagent-quiet-clause`: read ONLY:
1. `crates/vibe-wt/src/ops_remove.rs`
2. `crates/vibe-wt/src/ops_merge.rs`
3. `crates/vibe-wt/src/ops_trash.rs`
4. `crates/vibe-wt/src/ops_inspect/extra.rs`
5. `crates/vibe-wt/tests/e2e_cli.rs`
6. `crates/vibe-wt/tests/core_engine.rs`
7. `crates/vibe-reflink/tests/integration.rs`

### Exact Real Windows (`ssh base`, NT 10.0.26300) Findings to Fix
Running `cargo test -p vibe-reflink -p vibe-wt` live on real Windows (`base`) passed 7/7 `vibe-reflink` tests (including NTFS directory junctions!) and 7/7 `vibe-wt` `core_engine` tests, and caught 3 exact issues + 4 Windows unused-import warnings:

1. **Real Windows Bug (`ops_remove.rs` / `ops_merge.rs` — `os error 32` when removing current worktree):**
   - `e2e_merge_ff_rebase_squash_and_target_sync` failed at `crates/vibe-wt/tests/e2e_cli.rs:587`:
     `filesystem I/O error at C:\...\mergerepo.feat-ff: The process cannot access the file because it is being used by another process. (os error 32)`
   - **Root cause:** On Windows, a process CANNOT rename or delete its own current working directory (or any ancestor of its CWD). When `vwt remove` or `vwt merge` (post-merge cleanup) removes the worktree that the `vwt` process is currently inside (`current_dir` is inside `worktree_path`), `stage_to_trash` / `fs::rename(worktree_path, staged)` fails with `ERROR_SHARING_VIOLATION` (os error 32)!
   - **Fix:** In `ops_remove.rs` (before calling `stage_to_trash` / renaming `worktree_path`), check if `std::env::current_dir()` is equal to or inside `worktree_path` (compare canonicalized / verbatim-stripped paths); if so, call `std::env::set_current_dir(&fallback_dir)` (where `fallback_dir` is the repo's primary worktree or `git_common_dir`) BEFORE staging/renaming! Also note: `std::env::current_dir()` / `set_current_dir()` are NOT `env::var` reads (verify `cargo xtask conform check` reports 0 new `ambient-env` findings!).
   - Also check `ops_trash.rs::stage_to_trash`: if a transient Windows antivirus/handle lock causes `ErrorKind::PermissionDenied` or raw OS error 32 (`ERROR_SHARING_VIOLATION`), retry briefly (e.g. 5 × 50ms backoff) before returning an error!

2. **Windows Test Fix in `crates/vibe-wt/tests/e2e_cli.rs:167, 228`:**
   - The tests compared `vwt`'s cleanly-stripped path (`C:\...`, via `strip_verbatim_prefix`) against `std::fs::canonicalize(...)` (which returns `\\?\C:\...` on Windows).
   - Fix: use `vibe_wt::git::canonicalize_with_parents(...)` (or `strip_verbatim_prefix`) on the expected path in `e2e_cli.rs`!

3. **Windows Hook Test Fix in `crates/vibe-wt/tests/e2e_cli.rs:702`:**
   - `e2e_hooks_approval_fail_closed_ephemeral_yes_and_inspect_commands` used POSIX `printf '%s|%s' "$VWT_HOOK_PHASE" "${GIT_DIR:-SCRUBBED}" > ...` which fails under Windows `cmd /C` (`'printf' is not recognized`).
   - Fix: use `#[cfg(windows)]` command in that test (e.g., `echo %VWT_HOOK_PHASE%^|%GIT_DIR%> ...` or `powershell -NoProfile -Command ...` writing `phase|SCRUBBED` when `GIT_DIR` is unset) while keeping the POSIX `printf` on `#[cfg(not(windows))]`! Also double-check how `hooks/exec.rs` executes hooks on Windows (`cmd /C` vs `sh -c`) so the test matches the exact shell used!

4. **Silence 4 Windows `#[warn(unused_imports)]` Warnings:**
   - `crates/vibe-wt/src/ops_inspect/extra.rs:6`: gate `BTreeSet` under `#[cfg(unix)]`
   - `crates/vibe-reflink/tests/integration.rs:10`: gate `ensure_path_within_root` under `#[cfg(unix)]` (or add a Windows test using it!)
   - `crates/vibe-wt/tests/core_engine.rs:4`: gate `std::time::Duration` under `#[cfg(unix)]`
   - `crates/vibe-wt/tests/e2e_cli.rs:6`: gate `remove_tree_nofollow` under `#[cfg(unix)]` (or add a Windows junction no-follow test using `create_dir_junction` + `remove_tree_nofollow` — even better!!)

### Mandatory Verification Before Reporting `worker_done`
1. `rustfmt --edition 2024 --check` on all touched `.rs` files
2. `cargo clippy --no-deps -p vibe-reflink -p vibe-wt --all-targets -- -D warnings`
3. `bash tools/cargo-test-ran.sh -p vibe-reflink -p vibe-wt`
4. `cargo xtask fs-guard check && cargo xtask conform check` (0 new findings! Skip `specmap` inside worktree.)
5. Commit cleanly on `vwt/win-fix` (no `Co-authored-by`) and report commit SHA, touched files, and test counts.
