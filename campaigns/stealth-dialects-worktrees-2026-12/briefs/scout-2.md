##subagent-quiet-clause
You are Mode 1 Audit Scout 2 (read-only) for campaign `stealth-dialects-worktrees-2026-12` at pinned HEAD `a11688fd21ed545353bd4f9d51bfd32e62f8665f` in `/data/git/vibevm`.
Do NOT edit product files, do NOT run builds or tests, and do NOT commit.
Write your line-cited report ONLY to `/data/git/vibevm/campaigns/stealth-dialects-worktrees-2026-12/audit/raw/scout-2-discovery-init-and-cli.md`.

Read `/data/git/vibevm/campaigns/stealth-dialects-worktrees-2026-12/VISION.md` first, then inspect:
- `crates/vibe-workspace/src/discovery.rs`
- `crates/vibe-workspace/src/user_project/{stealth,location,bindings}.rs`
- `crates/vibe-cli/src/cli/init.rs` and `crates/vibe-cli/src/commands/init/{mod,dialect,stealth,root_role,help,prompts}.rs`
- `crates/vibe-cli/src/commands/change/{mod,home,apply,close,pin}.rs`
- `crates/vibe-cli/src/commands/check/` (root resolution)
- `crates/vibe-cli/src/commands/install/` (root resolution)
- `crates/vibe-cli/src/commands/spec/` and `coverage` / `facts` (root resolution)
- `vibevm/vibespecs/common/PROP-086-native-sdd-foundation.xml` and `PROP-088` (how `VibeSDD` vs `Classic` is represented in `vibe.toml`!)

Answer these 6 questions with exact `file:line` citations:
1. **`VibeSDD` vs `VibeVM Classic` vs `OpenSpec` vs `SpecKit` representation in `vibe.toml` and scaffold:** How does VibeVM distinguish a native `VibeSDD` project from `VibeVM Classic` today (e.g. `vibevm/vibespecs/changes/`, `process = ...`, `00-core.md` template, `sources`)? Recommend the cleanest, zero-regression representation for all 4 Process Modes!
2. **`vibe init` control flow & `--dialect` + `--stealth` conflict:** Trace the exact lines in `init/mod.rs` and `init/dialect.rs` where `--dialect` currently bypasses stealth dispatch, plus how `--process-mode` / `--dialect` / `--stealth-specs isolated|overlay` should integrate into both CLI and interactive wizard (including smart auto-detection of existing `openspec/` or `.specify/`/`specs/` in `<source_dir>`).
3. **`Workspace::discover_selected` and stealth target binding:** Trace `SelectedWorkspace` in `crates/vibe-workspace/src/discovery.rs`. Can `SelectedWorkspace` carry an optional `bound_target: Option<PathBuf>` (the active source checkout/worktree when discovered via stealth override or `--source-dir` + `--vibe-dir`)? Which CLI commands automatically gain transparent stealth support if `discover_selected` falls back to `resolve_stealth_override_for_path` when no `vibe.toml` exists in ancestors? Which commands MUST NOT fall back (e.g. `vibe init`, `vibe user override`)?
4. **`render_stealth_redirect` & `STEALTH-BOOT.md` dialect awareness:** How should `render_stealth_redirect(vibe_root, target_root)` read `vibe_root/vibe.toml` and emit crystal-clear, concise instructions naming the active Process Mode, exact dialect directories (`<vibe_dir>/openspec` in Isolated vs `<target_dir>/openspec` in Overlay; same for SpecKit), and prohibiting creating dialect files in the wrong tree?
5. **Explicit `--source-dir` / `--vibe-dir` parity across SDD commands:** Which commands (`vibe check`, `vibe change`, `vibe install`, `vibe spec`, `vibe where`, `vibe agent`, `vibe wt agent`, `vibe init`) need `--source-dir` / `--vibe-dir` or `--path` wiring so users can always override both directories from CLI?
6. **Line budgets & existing tests:** Report exact current physical line counts (`< 600` cap) of every candidate file in `vibe-workspace` and `vibe-cli`, and list existing tests that could be affected by `Workspace::discover_selected` stealth fallback or `vibe init` changes.

Placement: this machine (local), the user named it.
