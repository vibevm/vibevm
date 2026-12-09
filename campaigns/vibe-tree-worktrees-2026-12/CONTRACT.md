# Frozen Architectural Contract (Post-Gate F) — Cycle C (`vibe-tree-worktrees-2026-12`)

- **Spec Anchor:** `spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES`
- **VibeSDD Change:** `chg-80beaad62bf289deeaed23132d389f30`
- **Baseline Pin:** `ba17eab3f60741dcac4631da0853fc7143792301` (`WTW-00`)

## 1. Unified Settings, Prober & Identity Foundation (`WTW-01`)
1. **Durable `WorktreePrefs` (`tree/tui/settings/{ui_prefs.rs,tests.rs}` + `prefs/tui/{settings.rs,form/control.rs}`):**
   - Preserve existing keys (`default_view`, `family_mode`, `color_heuristic`, `monochrome_role`) and add durable user-layer keys under `[vibe.worktrees]`:
     - `right_pane_visible: bool` (default `true`)
     - `split_percent: u8` (default `50`, clamped `25..=75`)
     - `auto_threshold: u16` (default `8`, clamped `1..=64`)
     - `treemap_metric: TreemapMetric` (`Descendants` | `DiskBytes`, default `Descendants`)
   - Register `TreemapMetric::OPTIONS` in `prefs/tui/form/control.rs` and expose all four controls in `[7] Prefs -> Worktrees` (EN/RU), updating key/control assertions in `prefs/tui/settings.rs` and struct tests in `tree/tui/settings/tests.rs`.
   - Provide a generic layer-aware L1 setter preserving sibling keys and reporting higher-layer shadowing.
2. **Typed `ProbeOwner`, Coherent `WorktreeInventorySnapshot` & `FileManagerWidget` Hooks (`dir_prober/**`, `dir_meta_cache.rs`, `file_manager/{mod.rs,pane.rs}`, `files_bridge.rs`, `worktree_identity.rs`):**
   - Replace raw `u8` pane conventions with typed `ProbeOwner` (`Inventory = 0`, `FilesLeft = 1`, `FilesRight = 2`, `EmbeddedLeft = 3`) across both request submission and reply demuxing.
   - `Listing::Worktrees` retains live `WorktreeInfo` records in a local `WorktreeSnapshotRow { path, branch: Option<String>, head: Option<String>, is_detached: bool, is_locked: bool, is_primary: bool }` (preserving `head: None` for unborn HEAD, never fabricating an OID, deriving `is_primary` from verified primary worktree path / `.git` directory check) and performs **at most one** lock-free bounded `FamilyStore::read()` per common dir per listing on the worker thread (reused by Phase A so Phase A never re-reads `family.json`).
   - Emit `Update::WorktreeInventory(WorktreeInventorySnapshot)` (including sanitized `family_error: Option<String>` on corrupt/oversize family files) BEFORE slow Phase B Git status probes.
   - Add immutable read-only `DirMetaCache::iter()` and `DirMetaCache::peek(&Path)` (zero LRU mutation) plus `disk_bytes: Option<u64>`.
   - Add `FileManagerWidget::with_probe_owner(ProbeOwner)`, `is_busy() -> bool`, and receiver-preserving `retarget_left(PathBuf)` / `retarget_dual(PathBuf, PathBuf)` (refusing retarget while an FS op is in flight).
   - Provide shared read-only `workspace_tui/worktree_identity.rs` mapping paths via exact canonical match or deepest component-wise ancestor (rejecting `/app` vs `/app2` prefix collisions) plus canonical `ColorToken`.

## 2. Dual-Pane `[2] Worktrees`: List, Bricks, Squarified Treemap, Zoom Recoloring & Embedded Files (`WTW-02`)
1. Modular implementation under `workspace_tui/worktrees/**` (every `.rs` strictly `< 450` lines): `inventory.rs`, `probe.rs`, `accent.rs`, `list.rs`, `bricks.rs`, `squarify.rs`, `treemap.rs`, `embedded.rs`, `prefs.rs`, `render.rs`, `input.rs`, `tests_views.rs`, `tests_embedded.rs`.
2. Strictly view-local `ColorToken` zoom re-evaluation in `accent.rs` (NEVER writing to `DirMetaCache`, `FamilyStore`, or global policy): `K <= 8` → distinct local base slots `0..K-1`, `step = 0`, parent breadcrumb retains captured parent token; `K > 8 && family_mode` → parent base slot + OKLCH steps `1 + (rank % 4)`; `K > 8 && !family_mode` → 16-shade flat; monochrome override respected everywhere.
3. Worktree-only ASCII connector helper (`|-` / `` `- `` at Tier 0, `├─`/`└─` rich) — ZERO edits to `tree/tui/theme/glyphs.rs` or bare-Tree goldens.
4. Bruls–Huizing–van Wijk squarified treemap in bounded integer cell coordinates (`1 + live_descendant_count` or optional `DiskBytes` with whole-cluster fallback when incomplete), zero overlap, guaranteed progress, reachable overflow bucket/list fallback for tiny areas (`40×12` / 50–100 items), 2D nearest-center arrow nav, `Enter` drill-down, `Backspace` climb-up, `p` open in Tree.
5. Right-pane embedded `FileManagerWidget(SinglePane)` on `ProbeOwner::EmbeddedLeft`, retargeting via `retarget_left` only when highlighted worktree identity changes, `Tab` focus switch, `z` toggle, `[`/`]` split `25..=75`, `F` verified parent/primary compare into DualPane `[3] Files` (explicit refusal if unverified, never duplicating `left`), full modal/digits/paste/mouse/`F4`/`F8` isolation, receiver-preserving `retarget_dual` in `navigation.rs`, and live bidirectional toolbar ↔ `[7] Prefs -> Worktrees` sync without wiping unsaved Prefs form edits.

## 3. Guarded Worktree Lifecycle Actions (`WTW-03`)
1. Narrow `pub(crate) fn hydrate_and_finalize_child(...)` in `commands/wt/mod.rs` wrapping the exact protected hydration → `finalize_pending_child` sequence.
2. Unified `WorktreeCommand` dispatcher + immutable `WorktreeTargetRef` across List/Bricks/Treemap (`n` create/child + dirty transfer/`--no-stash` + host hydration & partial-failure reporting without retry; `m` parent-default merge + `expected_target_oid` + conservative `keep=true`; `d` leaf vs non-leaf `Cancel/Reparent/Recursive` + `DangerModal` preserving all 6 `vibe-wt` safety gates with `force=false, force_delete=false, yes=false`).
3. Bidirectional active-root / process-cwd / hidden-Files / recursive-descendant-cwd / busy interlock: refuse remove/merge-cleanup while a Files FS op is active, Prefs is dirty, or process cwd is inside any victim/descendant; refuse starting a Files FS op on a target owned by an active lifecycle job; rebind surviving `app.root`/panes cleanly after removal.

## 4. Cross-Tab Navigation (`WTW-04` — Browse Mode)
1. `F1` Search Everywhere: `Category::Worktree` (`WT` in worktree accent) + `Category::Dir` (`DIR` from `DirMetaCache::iter()`), `SearchOutcome::Selected { target, activation: Primary | Alternate }` (Press-only `Enter` & `Alt+Enter`, migrating `search_everywhere_tests.rs`, `search_render_tests.rs`, `tg/torrent_tests.rs`), browse-mode Worktrees quick actions, stale explicit `FocusWorktree` warning instead of row-0 fallback.
2. `chrome.rs` clickable rainbow active-worktree badge + `Alt+W` (EN/RU, Full & Zen) + `Option<TreeOrigin>` (`Contribute | Worktrees { common_dir, path }`) `← [2] Worktrees` return breadcrumb without touching bare-Tree 5 goldens.
3. `[4] Repos` side index of real local `version_dirs` paths in `repos/data.rs` (zero `PackageRow` struct breakage, zero false badges on Spot/Git-lock/remote rows!) + `[6] Contribute` `Outcome::{OpenFiles, FocusWorktree}` in `contrib/mod.rs` & `contrib_bridge.rs`.

## 5. `+wtui` Zen Selection Mode (`WTW-05`)
1. Optional selector UI mode (`+simple`/`+full`/`+zen`) on `WorktreeMods` ONLY alongside `+wtui`, read-only `files::resolve_ui_mode` behind dry-run exit, precedence: explicit `+simple` → legacy picker; explicit `+full` → Full selector; explicit `+zen` → Zen selector; resolved `Simple` → legacy picker; else Zen selector.
2. `Purpose::Browse | Purpose::SelectWorktree { originating_common }` with **centralized dispatch allowlist** across `Jobs`, `ForegroundRequest`, `FileManagerAction::RequestFsOp`, `quick_actions`, `mouse`, `settings_screen`, `worktrees/prefs`, and `n`/`m`/`d`/`a` so zero mutations/launches escape; `Enter` choose (with `Right`/`l` treemap drill), `q`/`Esc` cancel → `Ok(None)` AFTER full terminal/Kitty teardown; `wt/agent.rs` donor revalidation + unchanged `WorktreeLease` & PROP-076 launch.

## 6. Hard Engineering Invariants
- Every modified/new production `src/**` file strictly `< 600` lines (`< 450` in `workspace_tui/worktrees/**`, `repos/mod.rs < 570`, `mouse.rs < 500`).
- `crates/vibe-cli/src/main.rs` and all 5 bare-Tree snapshot goldens remain byte-identical to `ba17eab3f` (`env -u UPDATE_GOLDENS` + `git diff --exit-code`).
- Zero raw `std::fs`/`std::env` bypasses or production `.unwrap()`; `fs-guard` (`0 stale`), `conform` (`0 new`), and Windows GNU cross-check pass.
