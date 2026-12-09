##subagent-quiet-clause

# Mode 3 Execution Packet — `WTW-02` (Dual-Pane `[2] Worktrees`: List/Tree, Flat Brick Grid, Squarified Treemap Mosaic, Zoom Recoloring, Embedded Files & Bidirectional Prefs)

You are executing **Wave 2 (`WTW-02`)** of Cycle C (`vibe-tree-worktrees-2026-12`) on branch `wtw/WTW-02` rooted at `4106f12d4c4485cf87e5d6ffd712989cab6f6fc9`.

## Required Reading (Read Only What Is Listed)
1. `/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/CONTRACT.md` (Section 2 & Section 6)
2. `/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/entries/WTW-02.md`
3. Your permitted write files below, plus read-only inspection of:
   - `crates/vibe-cli/src/commands/workspace_tui/dir_prober/{mod.rs,worktree_inventory.rs}`
   - `crates/vibe-cli/src/commands/workspace_tui/worktree_identity.rs`
   - `crates/vibe-cli/src/commands/workspace_tui/file_manager/{mod.rs,state.rs,pane.rs}`
   - `crates/vibe-cli/src/commands/tree/tui/settings/ui_prefs.rs`
   - `crates/vibe-cli/src/commands/tree/tui/theme/{mod.rs,worktree_color.rs,glyphs.rs}`
   - `crates/vibe-cli/src/commands/workspace_tui/tui_store/dir_meta_cache.rs`
   - `crates/vibe-cli/src/commands/workspace_tui/screens.rs`

## Permitted Write Area (Edit ONLY These Files)
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/mod.rs`
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/inventory.rs` (NEW)
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/probe.rs` (NEW)
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/accent.rs` (NEW)
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/list.rs` (NEW)
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/bricks.rs` (NEW)
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/squarify.rs` (NEW)
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/treemap.rs` (NEW)
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/embedded.rs` (NEW)
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/prefs.rs` (NEW)
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/render.rs` (NEW)
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/input.rs` (NEW)
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/tests_views.rs` (NEW)
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/tests_embedded.rs` (NEW)
- `crates/vibe-cli/src/commands/workspace_tui/mod.rs`
- `crates/vibe-cli/src/commands/workspace_tui/shell.rs`
- `crates/vibe-cli/src/commands/workspace_tui/mouse.rs`
- `crates/vibe-cli/src/commands/workspace_tui/navigation.rs`
- `crates/vibe-cli/src/commands/workspace_tui/files_bridge.rs`
- `crates/vibe-cli/src/commands/workspace_tui/settings_screen.rs`
- `crates/vibe-cli/src/commands/workspace_tui/file_manager/input.rs`
- `crates/vibe-cli/src/commands/workspace_tui/file_manager/render.rs`

## Detailed Deliverables
1. **Immutable Joined Live Graph (`worktrees/inventory.rs` + `worktrees/probe.rs`):**
   - Build an immutable `WorktreeModel` from `WorktreeInventorySnapshot` (live `WorktreeSnapshotRow`s are membership authority; `FamilyDocument` is optional descriptive evidence).
   - Protect against corrupt/missing/cyclic/orphan `family.json` with a bounded visited-set traversal and iterative postorder `live_descendant_count`; show detached HEAD explicitly (`detached @<short_oid>` or `detached`), show sanitized degraded-family banner when `family_error.is_some()` (never silently pretending "has no children"!).
   - Track selection by stable `SelectionKey { common: Option<PathBuf>, family_id: Option<String>, path: PathBuf }` across refresh, view switch, resize, and zoom. Keep per-common remembered path and explicit focus matching.
   - Provide verified `compare_target(selected_path)` using the live inventory + family edges (parent worktree if live, else primary worktree if live and distinct — returning explicit `Err` when no verified target exists, never silently duplicating `left`!).
2. **View-Local Zoom-Recoloring (`worktrees/accent.rs`):**
   - Strictly view-local `ColorToken` map — **NEVER** write view-local colors into `DirMetaCache`, `FamilyStore`, or global policy!
   - When `policy.color_heuristic == false`: use monochrome semantic role via `theme.worktree_accent(0, 0, policy)`.
   - When `policy.color_heuristic == true`:
     - On a zoomed cluster (or visible sibling set) with `1 <= K <= 8`: assign distinct local base slots `0..K-1`, `step = 0` in stable child-ID order; the parent breadcrumb retains the parent's captured `ColorToken` rendered with the current `Theme` & `WorktreeColorPolicy`!
     - When `K > 8 && family_mode`: inherit the displayed parent's base slot (or each root branch's canonical slot at synthetic top level) and sibling `step = 1 + (stable_rank % 4)` via `theme.worktree_accent`.
     - When `K > 8 && !family_mode`: canonical slot + alternating `step = ((stable_rank / 8) % 2) as u8` (16-shade flat palette).
3. **Three Live Views (`list.rs`, `bricks.rs`, `squarify.rs`, `treemap.rs`):**
   - **Auto effective view:** `List` when `N <= prefs.auto_threshold`, `Bricks` when `N > prefs.auto_threshold` (falling back to `List` when left pane is too narrow for a card); `Treemap` is explicit via `v` / `Prefs`.
   - **List/Tree (`list.rs`):** flat or family preorder tree with worktree-only connector helper (`├─`/`└─` rich, `|-`/`` `- `` Tier 0 ASCII — ZERO edits to `tree/tui/theme/glyphs.rs` or bare-Tree goldens!), `←` collapse / move to parent, `→` expand / first child, per-repo collapsed IDs, sanitized cell-width-clipped labels, non-color cursor indicator.
   - **Flat Brick Grid (`bricks.rs`):** 2D rectangular grid (`cols = max(1, (w + 1) / 21)`, card height 3 or compact 1-line fallback on tiny height), 2D arrow navigation (`←/→/↑/↓` preserving column), row scrolling, click hit rects, identical actions to List.
   - **Squarified Treemap Mosaic (`squarify.rs` + `treemap.rs`):** Bruls–Huizing–van Wijk squarified layout in bounded integer cell coordinates (`weight = 1 + live_descendant_count`, or `DiskBytes` from `DirMetaCache::peek` with whole-cluster fallback to descendant weights + visible indicator when incomplete). Guaranteed progress, zero overlapping rects, zero-area prevention, reachable overflow bucket/page when area cannot hold all items (e.g., `40×12` with 50–100 items!). 2D nearest-center directional arrows (`←/→/↑/↓`) with deterministic ID tie-breaking; `Enter` on a cluster drills in (pushing `(parent_id, captured_parent_token, prior_selection)` onto zoom stack and re-evaluating local colors); `Backspace` climbs up; leaf `Enter` and `p` (even on a cluster!) open in `[1] Tree`.
4. **Embedded Right-Pane `FileManagerWidget(SinglePane)` (`worktrees/embedded.rs` + `files_bridge.rs` + `shell.rs` + `navigation.rs`):**
   - Instantiate `FileManagerWidget::new(FileManagerMode::SinglePane, path, None).with_probe_owner(ProbeOwner::EmbeddedLeft, None)`.
   - Retarget ONLY when highlighted worktree identity changes via `retarget_left(path)` (preserving subdirectory browsing across redraws and never dropping an active FS op receiver!).
   - In `probe_tick`: poll `ProbeOwner::EmbeddedLeft` only while `[2] Worktrees` right pane is visible, tick both `app.files` and `embedded_files` even when hidden so in-flight FS completions are never lost, and route `ProbeOwner::EmbeddedLeft` replies strictly to `embedded_files`!
   - `Tab` toggles focus `Inventory ↔ Files` when right pane is visible and no modal is open; `z` toggles right pane visibility (returns focus left on hide); `[` / `]` adjust split ratio by 5% (`25..=75`).
   - `F` from `[2] Worktrees` resolves verified `compare_target` and navigates via `NavIntent::OpenFiles { left, right: Some(verified) }` (using receiver-preserving `retarget_dual` in `navigation.rs`, refusing replacement if `[3] Files` is busy, and surfacing an explicit error instead of duplicating `left` when no verified target exists!).
   - Extract shared `dispatch_file_action(origin, action)` in `files_bridge.rs` so all 8 `FileManagerAction` variants work cleanly from BOTH `[3] Files` and `[2] Worktrees` right pane (`F4` editor reaches focused embedded Files BEFORE global next-tab in `shell.rs`, `F8` uses identical live Git-inventory worktree guard, modal digits/paste/mouse are captured before outer shortcuts!).
5. **Live Toolbar & Bidirectional `[7] Prefs -> Worktrees` Sync (`worktrees/{prefs,render,input}.rs`, `settings_screen.rs`, `mod.rs`, `mouse.rs`):**
   - Toolbar shows clickable pills: view (`Auto(List)`/`List`/`Bricks`/`Treemap`), `Family: ON/OFF`, `Color: Rainbow/Mono`, `Files: ON/OFF`, and Treemap breadcrumb (`main › feat/auth` colored with captured parent token).
   - EN/RU normalized hotkeys: `v`, `h`, `c`, `z`, `[`/`]`, `Tab`, `p`, `F`, `a`, `Enter`, `Backspace`, arrows/`hjkl`.
   - Single `WorkspaceApp::apply_worktree_prefs(prefs)` updates `worktree_prefs`, derives `color_policy`, refreshes layouts, and syncs bidirectionally: saving in `[7] Prefs` immediately updates `[2] Worktrees`, and toggling `v`/`h`/`c`/`z`/`[`/`]` in `[2] Worktrees` writes the L1 user preference via `ui_prefs`, updates effective state (honoring higher-layer shadowing and reporting write failures on read-only `VIBE_SETTINGS`), and refreshes `[7] Prefs` ONLY when its form has no unsaved edits!
   - Keep `mouse.rs` strictly `< 500` lines (keep Worktrees hit/click handling inside `worktrees/input.rs`!).
   - Put `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");` on all new `worktrees/*.rs` files.

## Hard Constraints
- Every `crates/vibe-cli/src/commands/workspace_tui/worktrees/*.rs` file MUST be strictly **`< 450` physical lines**!
- Every other modified `src/**` file MUST be strictly **`< 600` physical lines** (`mouse.rs < 500`).
- Do NOT touch `crates/vibe-cli/src/main.rs` or `crates/vibe-cli/src/commands/tree/tui/goldens/**`.
- Zero new raw `std::fs` / `std::env` bypasses or production `.unwrap()`.
- Zero `Co-authored-by` or AI/tool attribution. Do NOT `git push`.

## Mandatory Verification Gates (Run ALL Before Committing Locally on `wtw/WTW-02`)
1. `rustfmt --edition 2024 --check` on every changed/created `.rs` file.
2. `TMPDIR=/tmp bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe wtw2_` (must run real `wtw2_` witnesses proving: C4 zoom recoloring K=8→9→8 leaves `DirMetaCache` slots unchanged while assigning 0..K-1 local hues and retaining parent breadcrumb; H9 squarified treemap property tests for 0/1/50/100 items at 40×12 and 60×15 with zero overlap and reachable overflow; H8 corrupt/cyclic/detached/orphan family resilience; H2/H3/H7 embedded Files `EmbeddedLeft` non-collision, `F4` editor precedence over global next-tab, modal digits/paste/mouse isolation without tab switch, `F8` live worktree guard, receiver-preserving busy refusal, and `F` verified parent/primary compare + explicit refusal when unverified; M1 bidirectional toolbar ↔ `[7] Prefs` sync + unsaved Prefs protection + unwritable `VIBE_SETTINGS` refusal; M4 Tier 0 ASCII & CJK/control-char sanitization).
3. `TMPDIR=/tmp cargo test -p vibe-cli --bin vibe workspace_tui`
4. `env -u UPDATE_GOLDENS TMPDIR=/tmp cargo test -p vibe-cli --bin vibe tree::tui::snapshot`
5. `TMPDIR=/tmp cargo test -p vibe-cli --bin vibe prefs::tui`
6. `cargo check -p vibe-wt && cargo check -p vibe-wt --no-default-features && cargo check -p vibe-cli --all-targets`
7. `git diff --exit-code ba17eab3f -- crates/vibe-cli/src/main.rs crates/vibe-cli/src/commands/tree/tui/goldens`
8. `cargo xtask fs-guard check` (verify `0 stale` and zero violations).
9. `cargo xtask conform check` (verify `0 new`).
10. `wc -l` on every modified/created file (report exact final line counts in your completion message!).

Commit cleanly on `wtw/WTW-02` with a Conventional Commit message (no `Co-authored-by`, no push) and report exact commit hash, line counts, and gate results.

Placement: this machine (local), the user named it.
