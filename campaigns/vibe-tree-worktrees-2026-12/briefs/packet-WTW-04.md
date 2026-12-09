##subagent-quiet-clause

# Mode 3 Execution Packet — `WTW-04` (Cross-Tab Navigation: `F1` Search Everywhere `WT`+`DIR`, `chrome.rs` Rainbow Badge & `← [2] Worktrees`, `[4] Repos` & `[6] Contribute` Bridges)

You are executing **Wave 4 (`WTW-04`)** of Cycle C (`vibe-tree-worktrees-2026-12`) on branch `wtw/WTW-04` rooted at `6783e373b53ba5545544aa71274e224d3fd3e8d6`.

## Required Reading (Read Only What Is Listed)
1. `/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/CONTRACT.md` (Section 4 & Section 6)
2. `/data/git/vibevm/campaigns/vibe-tree-worktrees-2026-12/entries/WTW-04.md`
3. Your permitted write files below, plus read-only inspection of:
   - `crates/vibe-cli/src/commands/workspace_tui/worktree_identity.rs`
   - `crates/vibe-cli/src/commands/workspace_tui/tui_store/dir_meta_cache.rs`
   - `crates/vibe-cli/src/commands/workspace_tui/screens.rs`
   - `crates/vibe-cli/src/commands/workspace_tui/worktrees/{inventory.rs,prefs.rs,actions.rs}`
   - `crates/vibe-cli/src/commands/tree/tui/theme/{mod.rs,worktree_color.rs,glyphs.rs}`

## Permitted Write Area (Edit ONLY These Files)
- `crates/vibe-cli/src/commands/workspace_tui/search_worktrees.rs` (NEW)
- `crates/vibe-cli/src/commands/workspace_tui/search_everywhere.rs`
- `crates/vibe-cli/src/commands/workspace_tui/search_everywhere_tests.rs`
- `crates/vibe-cli/src/commands/workspace_tui/search_providers.rs`
- `crates/vibe-cli/src/commands/workspace_tui/search_render.rs`
- `crates/vibe-cli/src/commands/workspace_tui/search_render_tests.rs`
- `crates/vibe-cli/src/commands/workspace_tui/omni.rs`
- `crates/vibe-cli/src/commands/workspace_tui/quick_actions.rs`
- `crates/vibe-cli/src/commands/workspace_tui/tg/torrent_tests.rs`
- `crates/vibe-cli/src/commands/workspace_tui/chrome.rs`
- `crates/vibe-cli/src/commands/workspace_tui/runtime_project.rs`
- `crates/vibe-cli/src/commands/workspace_tui/help_modal.rs`
- `crates/vibe-cli/src/commands/workspace_tui/mod.rs`
- `crates/vibe-cli/src/commands/workspace_tui/shell.rs`
- `crates/vibe-cli/src/commands/workspace_tui/mouse.rs`
- `crates/vibe-cli/src/commands/workspace_tui/navigation.rs`
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/mod.rs`
- `crates/vibe-cli/src/commands/workspace_tui/worktrees/probe.rs`
- `crates/vibe-cli/src/commands/workspace_tui/repos/local_jump.rs` (NEW)
- `crates/vibe-cli/src/commands/workspace_tui/repos/data.rs`
- `crates/vibe-cli/src/commands/workspace_tui/repos/project_jump.rs`
- `crates/vibe-cli/src/commands/workspace_tui/repos/package_card.rs`
- `crates/vibe-cli/src/commands/workspace_tui/repos/package_card_render.rs`
- `crates/vibe-cli/src/commands/workspace_tui/repos/repo_card_render.rs`
- `crates/vibe-cli/src/commands/workspace_tui/repos/render.rs`
- `crates/vibe-cli/src/commands/workspace_tui/repos/profile_flow.rs`
- `crates/vibe-cli/src/commands/workspace_tui/repos/mod.rs`
- `crates/vibe-cli/src/commands/workspace_tui/contrib/mod.rs`
- `crates/vibe-cli/src/commands/workspace_tui/contrib_bridge.rs`
- `crates/vibe-cli/src/commands/workspace_tui/contrib/input.rs`
- `crates/vibe-cli/src/commands/workspace_tui/contrib/render.rs`
- `crates/vibe-cli/src/commands/workspace_tui/tests_cross_nav.rs` (NEW)

## Detailed Deliverables
1. **`F1` / Double-Shift Search Everywhere (`search_worktrees.rs` + `search_*` + `omni.rs` + `quick_actions.rs`):**
   - Add `Category::Worktree` (`WT`) and `Category::Dir` (`DIR`) with bilingual tab labels/hints; keep legacy target deserialization intact.
   - Add `Target::Worktree { common_dir: PathBuf, path: PathBuf }` and `Target::Dir { path: PathBuf }` (keep style/accent decoration OUTSIDE serialized `Target` so color/branch changes never break selection/recents!).
   - Build `WT` (from latest live `WorktreeModel` + usable `DirMetaCache::iter()`, zero synchronous FS/Git scan on `F1` open!) and `DIR` (from read-only `DirMetaCache::iter()`, including ordinary cached directories and Vibe projects!) inside `search_worktrees.rs`. Sanitize all display text (titles/subtitles/aliases) against control chars and wide CJK clipping!
   - Render `WT` badge/branch in `search_render.rs` using the exact `Theme::worktree_accent` style from `worktree_identity` (keep selection/highlight legible; include non-color branch/slot label in mono/T0 ASCII).
   - Upgrade `SearchOutcome::Selected { target: Target, activation: Activation }` (`Activation::{Primary, Alternate}`), migrating `search_everywhere_tests.rs`, `search_render_tests.rs`, and `tg/torrent_tests.rs`:
     - Only **Press** of unmodified `Enter` (`Primary`) or `Alt+Enter` (`Alternate`) activates; swallow Repeat/Release while open!
     - `WT` + `Primary` → `navigate(Screen::Worktrees, NavIntent::FocusWorktree { common_dir, path })` (auto-escalating Zen → Full via `navigate`!).
     - `WT` + `Alternate` → `navigate(Screen::Tree, NavIntent::OpenProject(path))` (keeping old tree/root/mode on failure with clear notice).
     - `DIR` + `Primary` → `navigate(Screen::Files, NavIntent::OpenFiles { left: path, right: None })`.
     - `DIR` + `Alternate` → if confirmed Vibe project (`vibe_coord.is_some()`), `navigate(Screen::Tree, NavIntent::OpenProject(path))`; otherwise refuse cleanly without closing/switching and show a clear notice!
     - Unsupported alternates (e.g. `Alt+Enter` on an Action) leave the palette open rather than running the primary action!
   - Add typed browse-mode quick actions in `quick_actions.rs`: `SetWorktreeView(List | Bricks | Treemap)`, `ToggleWorktreeFamily`, `ToggleWorktreeColor`, `WorktreeNewChild` (reusing the same `worktrees` prefs/dialog helpers — Wave 5 will add selector-mode allowlist gating, so keep Wave 4 clean browse-mode!).
   - **Stale explicit `FocusWorktree` (`M2`):** in `worktrees/probe.rs` + `worktrees/mod.rs`, when an explicit `FocusWorktree { common_dir, path }` fails to match any live worktree after listing arrives, show an explicit sanitized warning instead of silently pretending row 0 was the requested checkout!
2. **`[1] Tree` & `chrome.rs` Rainbow Active-Worktree Badge + `← [2] Worktrees` Return Breadcrumb:**
   - Replace `from_contrib: bool` with `tree_origin: Option<TreeOrigin>` (`TreeOrigin::Contribute` | `TreeOrigin::Worktrees { common_dir: PathBuf, path: PathBuf }`) across `mod.rs`, `runtime_project.rs`, `chrome.rs`, `navigation.rs`, and `contrib_bridge.rs`.
   - When jumping from `[2] Worktrees` → `[1] Tree` (`OpenProject`), capture `(common_dir, path)` into `TreeOrigin::Worktrees` on successful project replacement, render `← [2] Worktrees` (Tier 0 ASCII `<- [2] Worktrees`) in Full chrome, and clicking/activating it jumps back to exact `FocusWorktree { common_dir, path }`.
   - In `chrome.rs`: render clickable rainbow active-worktree badge (`▎⎇ branch`, `#slot` when known; Tier 0 ASCII `| WT branch`) using the active project's containing worktree from `worktree_identity` (sanitized, display-cell clipped, gracefully omitted if narrow without leaving stray hits).
   - Wire `Alt+W` (EN/RU physical key via `normalize_command_char`) in `shell.rs` + `chrome.rs` hit target so it works in BOTH Full and Zen (without inserting a chrome row in Zen and WITHOUT modifying standalone bare-Tree rendering or the 5 bare-Tree goldens!). Update `help_modal.rs` shortcuts cleanly.
3. **`[4] Repos` & `[6] Contribute` Worktree Bridges (`repos/local_jump.rs`, `repos/data.rs`, `contrib/mod.rs`, `contrib_bridge.rs`, `contrib/`):**
   - In `repos/data.rs`: retain optional real local package directory from `version_dirs` in a clean side index `LocalPathIndex` keyed by `(repo_id, group, name, version)` — do **NOT** add fields to `PackageRow` (avoiding churn in unrelated test literals!), do **NOT** guess paths from `PackageCard::root` or `RepoEntry.root`, and leave Spot / Git-lock / remote rows unbadged!
   - Put Repos local-jump lookup, badge rendering, and clean-card action helpers in `repos/local_jump.rs` (keeping `repos/mod.rs < 570` lines and `package_card_render.rs < 550` lines!). Expose view-only jumps to `[3] Files` (actual local package dir) and `[2] Worktrees` (`FocusWorktree` for its containing worktree root + common dir) on clean read-only views/cards without breaking captive forms/drafts/share/zoom!
   - In `contrib/mod.rs`: add `Outcome::OpenFiles(PathBuf)` and `Outcome::FocusWorktree { common_dir: PathBuf, path: PathBuf }`; annotate managed-package rows in `contrib/render.rs` with colored worktree markers via `worktree_identity`, bind non-conflicting local actions in `contrib/input.rs`, and route both `Outcome` variants cleanly through `WorkspaceApp::navigate` in `contrib_bridge.rs`!
4. Put `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");` on new files (`search_worktrees.rs`, `repos/local_jump.rs`, `tests_cross_nav.rs`).

## Hard Constraints
- Every `crates/vibe-cli/src/commands/workspace_tui/worktrees/*.rs` file MUST stay strictly **`< 450` physical lines**.
- Every other modified/new `src/**` file MUST stay strictly **`< 600` physical lines** (`repos/mod.rs < 570`, `mouse.rs < 500`).
- Do NOT touch `crates/vibe-cli/src/main.rs` or `crates/vibe-cli/src/commands/tree/tui/goldens/**`.
- Zero new raw `std::fs` / `std::env` bypasses or production `.unwrap()`.
- Zero `Co-authored-by` or AI/tool attribution. Do NOT `git push`.

## Mandatory Verification Gates (Run ALL Before Committing Locally on `wtw/WTW-04`)
1. `rustfmt --edition 2024 --check` on every changed/created `.rs` file.
2. `TMPDIR=/tmp bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe wtw4_` (must run real `wtw4_` witnesses in `tests_cross_nav.rs` proving:
   - F1 `WT` Enter → `[2] Worktrees` (escalating Zen→Full), `WT` Alt+Enter → `[1] Tree` `OpenProject`, `DIR` Enter → `[3] Files`, `DIR` Alt+Enter on confirmed Vibe project → `[1] Tree` vs non-project DIR refusal, Repeat/Release ignored, sanitized wide CJK + control-char WT/DIR labels, stale explicit `FocusWorktree` warns visibly instead of selecting row 0;
   - `chrome.rs` rainbow active-worktree badge + `Alt+W` (EN/RU in Full & Zen) + `← [2] Worktrees` return crumb on wide/narrow/Tier 0 ASCII;
   - `[4] Repos` real `version_dirs` local path badge & Files/Worktrees jump vs Spot/Git-lock/remote (no false badge!) and `[6] Contribute` managed-package worktree badge & Files/Worktrees jumps).
3. `TMPDIR=/tmp cargo test -p vibe-cli --bin vibe workspace_tui`
4. `env -u UPDATE_GOLDENS TMPDIR=/tmp cargo test -p vibe-cli --bin vibe tree::tui::snapshot`
5. `cargo check -p vibe-wt && cargo check -p vibe-wt --no-default-features && cargo check -p vibe-cli --all-targets`
6. `git diff --exit-code ba17eab3f -- crates/vibe-cli/src/main.rs crates/vibe-cli/src/commands/tree/tui/goldens`
7. `cargo xtask fs-guard check` (verify output contains `0 stale` and zero violations).
8. `cargo xtask conform check` (verify `0 new`).
9. `wc -l` on every modified/created file (report exact final line counts in your completion message!).

Commit cleanly on `wtw/WTW-04` with a Conventional Commit message (no `Co-authored-by`, no push) and report exact commit hash, line counts, and gate results.

Placement: this machine (local), the user named it.
