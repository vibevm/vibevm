# Entry SDW-01 — Core Schema (`SourceAnchor`, `ProcessMode`), Bounded Dialect Capture, Stealth Discovery, Per-Worktree Mirrors & Dialect-Aware Redirect

**Wave:** 1 (branch `sdw/SDW-01`)
**Depends on:** Spec anchor commit on `main`
**Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES`

## Allowed Write Area
- `crates/vibe-core/src/manifest/mod.rs`
- `crates/vibe-core/src/manifest/process_mode.rs` *(new)*
- `crates/vibe-core/src/manifest/project.rs` *(strictly `< 600` lines — currently 595; keep net additions `<= 4` lines by placing logic in `process_mode.rs`)*
- `crates/vibe-core/src/manifest/document/constructors.rs` *(add `process_mode: None`)*
- `crates/vibe-core/src/manifest/document/validation.rs` *(currently 583 lines — add thin delegation calls to `process_mode` & `anchor` validators in `Manifest::validate()`, keeping `< 595` lines!)*
- `crates/vibe-core/src/manifest/source_descriptor/mod.rs` *(strictly `< 600` lines — currently 552; extract helpers into `anchor.rs`)*
- `crates/vibe-core/src/manifest/source_descriptor/anchor.rs` *(new)*
- `crates/vibe-core/src/manifest/source_descriptor/mount.rs`
- `crates/vibe-core/src/manifest/source_descriptor/dialect_tests.rs`
- `crates/vibe-facts/src/lib.rs` *(re-export `capture_dialect_tree_anchored`, `DialectCaptureLimits`)*
- `crates/vibe-facts/src/scan.rs` *(currently 570 lines — thin re-exports only)*
- `crates/vibe-facts/src/scan/dialect.rs`
- `crates/vibe-workspace/src/discovery.rs`
- `crates/vibe-workspace/src/install.rs` *(re-export `sync_node_dialect_mirrors_anchored`)*
- `crates/vibe-workspace/src/install/dialect_mirror.rs`
- `crates/vibe-workspace/src/install/dialect_mirror/tests.rs`
- `crates/vibe-workspace/src/install/bootgen.rs` *(preserve `write_host_mirrors` for `Project` rows; add `write_host_mirrors_for_target`)*
- `crates/vibe-workspace/src/install/bootgen/native_managed.rs` *(match `write_host_mirrors` skip of unbound `Target` rows)*
- `crates/vibe-workspace/src/where_ctx/sources.rs`
- `crates/vibe-workspace/src/where_ctx/position.rs`
- `crates/vibe-workspace/src/where_ctx/layers.rs`
- `crates/vibe-workspace/src/where_ctx/phrase.rs`
- `crates/vibe-workspace/src/tree/v2.rs`
- `crates/vibe-workspace/src/user_project/stealth.rs`
- `crates/vibe-workspace/src/user_project/stealth_cleanup.rs` *(new, to keep `stealth.rs < 600`)*
- `crates/vibe-workspace/src/extension_world/tests.rs` *(add `process_mode: None`)*
- Minimal struct-literal / call-site updates ONLY for compilation across workspace:
  - `crates/vibe-install/tests/recording_behaviour.rs` *(add `process_mode: None`)*
  - `crates/vibe-lifecycle/src/state/tasks.rs` *(update `SelectedWorkspace` destructuring with `..` if needed)*
  - `crates/vibe-requirements/src/change/dialect_list_cases.rs` *(add `bound_target: None`)*
  - `crates/vibe-cli/src/commands/init/root_role.rs` *(add `process_mode: None`)*
  - `crates/vibe-cli/src/commands/agent/launch/stealth_boot.rs` *(pass `None` as 2nd arg to `render_stealth_redirect` until SDW-04 updates it)*
  - `crates/vibe-cli/tests/cli_change_dialect.rs` *(add `bound_target: None`)*

## Required Deliverables
1. **`SourceAnchor` (`vibe-core`):**
   - `SourceAnchor::{Project, Target}` (`#[default] Project`, `rename_all = "lowercase"`, omitted on serialize when `Project` so `a_dialect_row_parses_and_writes_its_eight_keys_in_order` passes byte-identically).
   - Accessor `SourceDescriptor::anchor(&self) -> SourceAnchor`.
   - Validation (wired into `Manifest::validate()` in `document/validation.rs` for BOTH parsed and programmatically constructed manifests!): `Target` allowed ONLY when `interpretation == SourceInterpretation::Dialect` AND only on `[project]` manifests (refused on `[package]` manifests!).
2. **`ProcessMode` (`vibe-core`):**
   - `ProcessMode::{VibeSdd, Classic, OpenSpec, SpecKit}` (`"vibesdd" | "classic" | "openspec" | "speckit"`), optional `pub process_mode: Option<ProcessMode>` on `ProjectSection` (`#[serde(default, skip_serializing_if = "Option::is_none")]`).
   - Do NOT alter `[project].process` (`PROP-088`).
   - Validate contradictions in `Manifest::validate()`: `Some(ProcessMode::OpenSpec)` refuses a sole non-openspec dialect source; `Some(ProcessMode::SpecKit)` refuses a sole non-speckit dialect source.
3. **Mirror path & deletion-stable checkout keys (`vibe-core` + `vibe-workspace`):**
   - Retain `mount_directory(mount: &str) -> String` = `"vibevm/vibespecs/<mount>"` 100% unchanged!
   - Add `target_mirror_directory(checkout_key: &str, mount: &str) -> String` returning `".vibe/mirrors/<checkout_key>/<mount>"` (validating 16-char lowercase ASCII hex `checkout_key`).
   - Add `checkout_key_from_canonical(&Path) -> String` (16-hex, NO `canonicalize()`), `exclude_owner_key_from_canonical(&Path) -> String` (64-hex matching `stealth.rs`), and `checkout_key(&Path) -> Result<String>` (canonicalizes then delegates).
4. **Bounded dialect capture (`vibe-facts/src/scan/dialect.rs`, re-exported via `scan.rs` & `lib.rs`):**
   - Enforce `DialectCaptureLimits` (`max_files: 4096`, `max_file_bytes: 2 MiB`, `max_total_bytes: 32 MiB`, `max_depth: 32`) with typed refusal on overflow (never silent truncation).
   - Retain `capture_dialect_tree` unchanged (`target_root: None`) and export `capture_dialect_tree_anchored(project_root: &Path, target_root: Option<&Path>, row: &SourceDescriptor, limits: DialectCaptureLimits) -> Result<SourceTree>` (refusing `Target` when `target_root` is `None` or overlaps `project_root`).
5. **Stealth discovery & `SelectedWorkspace.bound_target` (`vibe-workspace/src/discovery.rs`):**
   - Preserve `SelectedWorkspace.selected: RelPath` and add `pub bound_target: Option<PathBuf>`.
   - Keep `Workspace::discover_selected(start)` strictly unchanged (`bound_target: None`) so `init`, `user_override`, and non-node refusals are unaffected!
   - Add `Workspace::discover_selected_with_stealth(start: impl AsRef<Path>, explicit_vibe_dir: Option<&Path>, explicit_source_dir: Option<&Path>) -> Result<SelectedWorkspace>`:
     - Supports explicit `--vibe-dir` + optional `--source-dir` (even without persistent binding!).
     - Falls back to `resolve_stealth_override_for_path` ONLY on `WorkspaceError::NoManifest` after a strict no-follow check confirms NO `vibe.toml` file/dir/dangling-symlink/unreadable entry exists in ancestors up to Git top (NEVER swallowing `WorkspaceError::Manifest` or `SelectedPathNotNode`!).
     - Populates `bound_target = Some(canonical_target_top)`.
6. **Per-worktree isolated mirrors & `where_ctx` target propagation (`vibe-workspace`):**
   - Retain `sync_node_dialect_mirrors` unchanged (`bound_target: None`) and export `sync_node_dialect_mirrors_anchored(node_root: &Path, manifest: &Manifest, bound_target: Option<&Path>) -> Result<MirrorSyncReport>` via `install.rs`.
   - `write_host_mirrors(workspace)` in `bootgen.rs` / `native_managed.rs` reconciles ONLY `SourceAnchor::Project` rows (skipping `Target` rows when called without target authority); add `write_host_mirrors_for_target(workspace, bound_target)` for anchored installs.
   - For `SourceAnchor::Target`: acquire persistent exclusive OS lock `<node_root>/.vibe/mirrors/<key>/.mirror.lock` (no-follow ancestry) **BEFORE** capture/preflight and hold it through atomic publication and pruning strictly inside `<node_root>/.vibe/mirrors/<key>/<mount>/`.
   - Thread `bound_target: Option<&Path>` cleanly through `where_ctx/{position,layers,phrase,sources}.rs` and `tree/v2.rs`.
7. **Dialect-aware redirect, protected materialize & serialized exclude cleanup (`vibe-workspace/src/user_project/{stealth,stealth_cleanup}.rs`):**
   - Upgrade `render_stealth_redirect(vibe_root: &Path, target_root: Option<&Path>) -> String` to name Process Mode, `<vibe_root>`, `<target_root>`, and explicit Isolated vs Overlay dialect authoring rules.
   - Add `materialize_protected(repo: &Repository, root: &Path, remove: bool, protected_names: &[&str]) -> Result<LocalReport>` (`materialize` delegates with `&[]`) so dirty-transferred managed-header files in `protected_names` are skipped (`skipped_unmanaged`) rather than overwritten!
   - Serialize ALL `<common_dir>/info/exclude` mutations (`materialize`, `materialize_protected`, `cleanup_worktree_stealth_artifacts`) under a persistent non-unlinked `<common_dir>/info/.vibe-stealth-exclude.lock`!
   - Add `has_managed_redirects(worktree_top: &Path) -> bool` and `cleanup_worktree_stealth_artifacts(settings_root: Option<&Path>, common_dir: &Path, canonical_worktree_path: &Path) -> Result<()>` (uses `*_from_canonical` keys — NEVER calls `canonicalize()` on deleted paths — removes `# worktree <64-hex>` under exclude lock, acquires `.mirror.lock` to remove only `<mount>/` subdirs without unlinking `.mirror.lock`, and removes `STEALTH-BOOT-<16-hex>.md`).

## Mandatory Verification Gates
1. `rustfmt --edition 2024 --check` on all modified/created files; every modified/created `.rs` file `< 600` physical lines.
2. Focused new tests: `source_anchor_default_roundtrip`, `process_mode_roundtrip_and_validation`, `overlay_worktree_mirrors_are_isolated`, `target_anchor_requires_bound_checkout`, `speckit_dot_target_capture_limits`, `discover_selected_with_stealth_preserves_malformed_manifest_error`, `render_stealth_redirect_isolated_and_overlay`, `cleanup_worktree_stealth_artifacts_preserves_sibling_owner`.
3. `TMPDIR=/tmp cargo test --locked -p vibe-core manifest::source_descriptor::`
4. `TMPDIR=/tmp cargo test --locked -p vibe-core manifest::project::`
5. `TMPDIR=/tmp cargo test --locked -p vibe-facts scan::`
6. `TMPDIR=/tmp cargo test --locked -p vibe-workspace install::dialect_mirror::`
7. `TMPDIR=/tmp cargo test --locked -p vibe-workspace user_project::`
8. `TMPDIR=/tmp cargo test --locked -p vibe-workspace lib::tests::`
9. `cargo check --locked --workspace --all-targets`
10. `cargo xtask fs-guard check` (`0 stale`) and `cargo xtask conform check` (`0 new`).
11. Commit locally on `sdw/SDW-01` (zero AI attribution, NO `git push`).
