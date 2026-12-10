# Entry SDW-04 — `vibe-wt` Worktree Synergy, Per-Worktree `STEALTH-BOOT`, `+child --dry-run` Fix, Redirect Propagation, Removal Cleanup & TUI Stealth Badge

**Wave:** 3 (branch `sdw/SDW-04`, parallel with `SDW-03`)
**Depends on:** `SDW-02` merged on `main`
**Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES`

## Allowed Write Area (Strictly Disjoint from `SDW-03`!)
- `crates/vibe-wt/src/cli/mod.rs` *(add optional `on_removed: Option<Box<dyn Fn(&Path, &[PathBuf])>>` callback on `HostHooks` — zero `vibe-workspace` dependency in `vibe-wt`!)*
- `crates/vibe-wt/src/cli/dispatch.rs` *(invoke `on_removed` with `(common_dir, actually_removed_canonical_paths)` on `Remove` including `--recursive` and `Prune`, NEVER on `--dry-run`, retained, or skipped entries!)*
- `crates/vibe-wt/src/main.rs` *(add `on_removed: None` to `HostHooks` literal)*
- `crates/vibe-wt/tests/standalone_dispatch.rs` *(add `on_removed: None` to `HostHooks` literal)*
- `crates/vibe-cli/src/commands/wt/mod.rs`
- `crates/vibe-cli/src/commands/wt/hydrate.rs`
- `crates/vibe-cli/src/commands/wt/agent.rs`
- `crates/vibe-cli/src/commands/agent/launch.rs` *(598 lines — MUST extract stealth delivery into `stealth_boot.rs` so `launch.rs <= 575` lines!)*
- `crates/vibe-cli/src/commands/agent/launch/stealth_boot.rs`
- `crates/vibe-cli/src/commands/agent/launch/preview.rs`
- `crates/vibe-cli/src/commands/agent/launch/worktree_exit.rs`
- `crates/vibe-cli/src/commands/workspace_tui/dir_prober/phase_a.rs`
- `crates/vibe-cli/src/commands/workspace_tui/dir_prober/mod.rs`
- `crates/vibe-cli/tests/cli_wt_stealth_synergy.rs` *(new integration test suite)*

**FORBIDDEN (owned by `SDW-03`):** `cli/**`, `commands/init/**`, `commands/change/**`, `commands/check.rs`, `commands/install/**`, `commands/spec/**`, `commands/stealth_select.rs`.

## Required Deliverables
1. **Per-worktree atomic `STEALTH-BOOT-<checkout-key>.md` (`stealth_boot.rs` + `launch.rs`):**
   - `write_lane(source_root: &Path, target_dir: &Path) -> Result<(PathBuf, String)>`:
     - Computes `key = vibe_workspace::user_project::stealth::checkout_key(target_dir)?`.
     - Renders `render_stealth_redirect(source_root, Some(target_dir))` and writes via unique same-directory temp file (`tempfile::NamedTempFile::new_in(&local_dir)` + `persist(&lane_path)`) with no-follow directory verification so concurrent launches on the SAME worktree AND DIFFERENT worktrees never race or clobber each other!
   - Extract the `!opted_in && source_root != target_dir` delivery block out of `launch.rs` into `stealth_boot.rs` so `launch.rs <= 575` physical lines!
2. **Fix M4 (`+child --dry-run` and pending `+wt` preview bug in `wt/agent.rs` + `preview.rs`):**
   - Pass `donor: Option<&'a Path>` separately from `source` on `Preview`: `parent_snapshot` ALWAYS queries `donor` (the actual Git worktree), NEVER `source_root` (which may be a non-Git external `--vibe-dir` or a separate specs Git repo!).
   - For pending `+child` / `+wt` dry-runs in `wt/agent.rs`, call `launch::resolve_source_project(origin_cwd, &donor, request.vibe_dir.as_deref(), "pending")?` so implicit stealth bindings are accurately shown in preview.
3. **Fix M1 (Protected `materialize-local` propagation on child/new worktree creation in `wt/hydrate.rs`):**
   - When `dst` has no `vibe.toml`, check if `dst` resolves an enabled stealth override AND `src` has Vibe-managed redirects (`stealth::has_managed_redirects(src)`):
     - Extract top-level filenames from `protected` (`ProtectionManifest`) and call `stealth::materialize_protected(&repo, &vibe_root, false, &protected_names)` for `dst` so dirty-transferred managed-header files are 100% preserved while unprotected missing redirects are created with `dst`'s own `# worktree <64-hex>` section in `<common_dir>/info/exclude`!
     - Never create `vibe.toml` or copy `vibedeps` into `dst`.
4. **Fix M2 (Cleanup of removed worktree's stealth artifacts on `vibe wt remove`, `--recursive`, `prune`, and `+remove`):**
   - Wire `HostHooks.on_removed` in `vibe-wt/src/cli/{mod,dispatch}.rs` and `vibe-cli/src/commands/wt/mod.rs` so EVERY actually-removed canonical worktree path (ordinary remove, recursive remove, prune including already-missing worktree paths!) invokes `stealth::cleanup_worktree_stealth_artifacts(settings.as_deref(), common_dir, removed_path)` — NEVER on `--dry-run`, retained, or skipped targets, and NEVER calling `canonicalize()` on deleted paths!
   - Also call `stealth::cleanup_worktree_stealth_artifacts` after `+remove` in `agent/launch/worktree_exit.rs`.
5. **Fix M3 (Read-only stealth project detection in Files & Worktrees TUI `dir_prober/phase_a.rs`):**
   - When a Git checkout has no local `vibe.toml`, perform a bounded read-only lookup (`resolve_stealth_override_for_path` when `settings_dir()` already exists on disk — NEVER creating or mutating settings!) and read its `vibe.toml` coordinate so stealth worktrees display their Vibe project badge (`vibe_coord`) in `[2] Worktrees` and `[3] Files`!

## Mandatory Verification Gates
1. `rustfmt --edition 2024 --check` on all modified/created files; every file `< 600` physical lines (`launch.rs <= 575`!).
2. Focused new integration tests in `crates/vibe-cli/tests/cli_wt_stealth_synergy.rs`:
   - `wt_agent_concurrent_worktrees_and_same_worktree_stealth_boot_lanes`
   - `wt_agent_pending_child_dry_run_uses_donor_for_parent_and_stealth_for_source` (implicit binding, non-Git external `--vibe-dir`, and separate-Git external `--vibe-dir`)
   - `wt_switch_child_propagates_materialize_local_preserving_dirty_openspec_and_dirty_managed_redirect`
   - `wt_remove_recursive_prune_and_agent_remove_clean_exclude_mirrors_and_boot_lane_preserving_siblings` (including already-missing prune path and `--dry-run` no-op!)
   - `dir_prober_phase_a_detects_stealth_project_read_only`
3. `TMPDIR=/tmp cargo test --locked -p vibe-wt`
4. `TMPDIR=/tmp cargo test --locked -p vibe-cli --bin vibe commands::workspace_tui::dir_prober::`
5. `TMPDIR=/tmp cargo test --locked -p vibe-cli --test cli_wt_stealth_synergy --test cli_wt_agent --test cli_wt_family --test cli_stealth_override`
6. `cargo check --locked --workspace --all-targets`
7. `cargo xtask fs-guard check` (`0 stale`) and `cargo xtask conform check` (`0 new`).
8. Commit locally on `sdw/SDW-04` (zero AI attribution, NO `git push`).
