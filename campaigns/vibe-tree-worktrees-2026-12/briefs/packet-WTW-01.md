##subagent-quiet-clause

# Mode 3 Execution Packet — `WTW-01` (Cycle C Foundation: Durable `WorktreePrefs`, Typed `ProbeOwner`, Coherent `WorktreeInventorySnapshot` & `worktree_identity`)

You are executing **Wave 1 (`WTW-01`)** of Cycle C (`vibe-tree-worktrees-2026-12`) on branch `wtw/WTW-01` rooted at `ba17eab3f60741dcac4631da0853fc7143792301`.

## Required Reading (Read Only What Is Listed)
1. `/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/CONTRACT.md` (Section 1 & Section 6)
2. `/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/entries/WTW-01.md`
3. Your permitted write files below, plus read-only inspection of `crates/vibe-wt/src/git/default_branch.rs`, `crates/vibe-wt/src/family/{mod.rs,model.rs,store.rs}`, and `crates/vibe-cli/src/commands/tree/tui/theme/worktree_color.rs` to verify exact public types.

## Permitted Write Area (Edit ONLY These Files)
- `crates/vibe-cli/src/commands/tree/tui/settings/ui_prefs.rs`
- `crates/vibe-cli/src/commands/tree/tui/settings/tests.rs`
- `crates/vibe-cli/src/commands/prefs/tui/settings.rs`
- `crates/vibe-cli/src/commands/prefs/tui/form/control.rs`
- `crates/vibe-cli/src/commands/workspace_tui/dir_prober/mod.rs`
- `crates/vibe-cli/src/commands/workspace_tui/dir_prober/phase_a.rs`
- `crates/vibe-cli/src/commands/workspace_tui/dir_prober/worktree_inventory.rs` (NEW)
- `crates/vibe-cli/src/commands/workspace_tui/dir_prober/tests.rs`
- `crates/vibe-cli/src/commands/workspace_tui/tui_store/dir_meta_cache.rs`
- `crates/vibe-cli/src/commands/workspace_tui/file_manager/mod.rs`
- `crates/vibe-cli/src/commands/workspace_tui/file_manager/pane.rs`
- `crates/vibe-cli/src/commands/workspace_tui/files_bridge.rs`
- `crates/vibe-cli/src/commands/workspace_tui/worktree_identity.rs` (NEW)
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/mod.rs`
- `crates/vibe-cli/src/commands/workspace_tui/mod.rs`

## Detailed Deliverables
1. **Durable `WorktreePrefs` & `[7] Prefs -> Worktrees`:**
   - Add `TreemapMetric { Descendants, DiskBytes }` (`OPTIONS = ["descendants", "disk-bytes"]`, default `Descendants`) and durable `[vibe.worktrees]` fields on `WorktreePrefs`:
     - `right_pane_visible: bool` (default `true`)
     - `split_percent: u8` (default `50`, clamped `25..=75`)
     - `auto_threshold: u16` (default `8`, clamped `1..=64`)
     - `treemap_metric: TreemapMetric` (default `Descendants`)
   - Update `tree/tui/settings/tests.rs` struct literals and add assertions for defaults, round-trip, and clamping.
   - Register `TreemapMetric::OPTIONS` in `prefs/tui/form/control.rs`, add all 4 controls to `[7] Prefs -> Worktrees` in `prefs/tui/settings.rs` (EN/RU), and update `prefs/tui/settings.rs` assertions.
   - Add a generic layer-aware L1 writer (e.g. `set_worktree_pref_key` / `save_worktree_prefs_l1`) reusing the sibling-preserving + higher-layer shadowing pattern of `set_default_mode`.
   - Retain resolved `worktree_prefs: WorktreePrefs` on `WorkspaceApp` (alongside `color_policy` derived from it).
2. **Typed `ProbeOwner` & Coherent `WorktreeInventorySnapshot`:**
   - Define `pub(crate) enum ProbeOwner { Inventory, FilesLeft, FilesRight, EmbeddedLeft }` (Copy/Eq/Hash) and replace raw `u8` pane IDs across `dir_prober`, `file_manager`, `files_bridge`, `worktrees`, and `dir_prober/tests.rs`.
   - In `dir_prober/worktree_inventory.rs` + `dir_prober/mod.rs`: when handling `Listing::Worktrees(root)`, retain live `WorktreeInfo` records in a local `WorktreeSnapshotRow { path, branch: Option<String>, head: Option<String>, is_detached: bool, is_locked: bool, is_primary: bool }` (preserving `head: None` for unborn HEAD, never fabricating an OID, deriving `is_primary` from verified canonical primary worktree path / `.git` dir check).
   - Perform **at most one** lock-free bounded `FamilyStore::new(&common).read()` per common dir per listing on the worker thread, share that loaded `Option<FamilyDocument>` with Phase A (so Phase A does NOT re-read `family.json`!), and emit `Update::WorktreeInventory(WorktreeInventorySnapshot)` (carrying `common_dir`, live rows, optional `FamilyDocument`, and sanitized `family_error: Option<String>` on corrupt/oversize family files) BEFORE slow Phase B status probes.
   - Update `worktrees/mod.rs` to consume `Update::WorktreeInventory` cleanly (keeping existing Cycle B behavior green until `WTW-02` replaces the UI).
3. **`DirMetaCache` & `FileManagerWidget` Foundations:**
   - Add `pub(crate) fn iter(&self) -> impl Iterator<Item = (&PathBuf, &DirMeta)>` and `pub(crate) fn peek(&self, path: &Path) -> Option<&DirMeta>` (zero LRU mutation) plus `#[serde(default)] pub disk_bytes: Option<u64>` on `DirMeta`.
   - Add `FileManagerWidget::with_probe_owner(mut self, left: ProbeOwner, right: Option<ProbeOwner>) -> Self`, `pub(crate) fn is_busy(&self) -> bool`, and receiver-preserving `pub(crate) fn retarget_left(&mut self, dir: PathBuf) -> bool` / `pub(crate) fn retarget_dual(&mut self, left: PathBuf, right: PathBuf) -> bool` (returning `false` without dropping the receiver if `is_busy()` is true!).
4. **Shared `workspace_tui/worktree_identity.rs`:**
   - Provide `ColorToken { pub slot: u64, pub step: u8 }` and pure read-only lookup `resolve_worktree_identity(...)` matching exact canonical path or deepest component-wise ancestor among verified worktree roots (never string-prefix matching `/app` vs `/app2`!).
   - Keep `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");` on new files.

## Hard Constraints
- Every modified/new production `src/**` file MUST stay strictly `< 600` physical lines.
- Do NOT touch `crates/vibe-cli/src/main.rs` or `crates/vibe-cli/src/commands/tree/tui/goldens/**`.
- Do NOT introduce new raw `std::fs` / `std::env` bypasses or production `.unwrap()`.
- Zero `Co-authored-by` or AI/tool attribution in code, comments, or commits. Do NOT `git push`.

## Mandatory Verification Gates (Run ALL Before Committing Locally on `wtw/WTW-01`)
1. `rustfmt --edition 2024 --check` on every changed/created `.rs` file.
2. `TMPDIR=/tmp bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe wtw1_` (must run real `wtw1_` witnesses for: prefs defaults/clamping/L1 shadowing/`TreemapMetric::OPTIONS`, `ProbeOwner` non-collision, `WorktreeInventorySnapshot` detached/unborn/corrupt-family/single-read/inventory-before-status, `worktree_identity` component-wise prefix rejection, and `FileManagerWidget::is_busy` + `retarget_left`/`retarget_dual`).
3. `TMPDIR=/tmp cargo test -p vibe-cli --bin vibe tree::tui::settings`
4. `TMPDIR=/tmp cargo test -p vibe-cli --bin vibe prefs::tui`
5. `TMPDIR=/tmp cargo test -p vibe-cli --bin vibe workspace_tui`
6. `env -u UPDATE_GOLDENS TMPDIR=/tmp cargo test -p vibe-cli --bin vibe tree::tui::snapshot`
7. `cargo check -p vibe-wt && cargo check -p vibe-wt --no-default-features && cargo check -p vibe-cli --all-targets`
8. `git diff --exit-code ba17eab3f -- crates/vibe-cli/src/main.rs crates/vibe-cli/src/commands/tree/tui/goldens`
9. `cargo xtask fs-guard check` (verify output contains `0 stale` and zero violations).
10. `cargo xtask conform check` (verify `0 new`).
11. `wc -l` on every modified/created file (report exact final line counts in your completion message!).

Commit cleanly on `wtw/WTW-01` with a Conventional Commit message (no `Co-authored-by`, no push) and report exact commit hash, line counts, and gate results.

Placement: this machine (local), the user named it.
