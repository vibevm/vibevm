##subagent-quiet-clause

Do NOT run the repository boot sequence (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`, `vibevm/vibespecs/boot/**`). Read ONLY the files named in this brief and the modules you inspect. Make ZERO edits to product/source files — this is a strictly read-only Mode 1 adversarial audit!

# Mode 1 Cold Skeptic (Cycle B) — Adversarial Audit of TUI Shell, Async Probing, File Operations & Line Budgets

- **Campaign:** `vibe-files-and-shell-2026-12`
- **Write ONLY this report:** `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/audit/raw/cold-skeptic.md`
- **Read first:**
  - `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/VISION.md`
  - `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/audit/SCOPE.md`
  - `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/audit/BASELINE.md`

## Adversarial Attack Surface (Rank Every Finding: Critical / High / Medium)
Inspect `crates/vibe-cli/src/main.rs`, `crates/vibe-cli/src/commands/workspace_tui/**`, `crates/vibe-cli/src/commands/tree/tui/**`, `crates/vibe-cli/src/commands/prefs/tui/**`, and `crates/vibe-wt/src/picker/**` and attack EVERY weak seam:
1. **Terminal Lifecycle, Raw Mode, Kitty Keyboard Protocol & External Process Handoffs:**
   - What happens if `PushKeyboardEnhancementFlags` is called on a terminal that doesn't support it (or over SSH / tmux / Windows ConPTY) — and what happens on panic or early error return? How must cleanup guarantee restoring terminal state?
   - `F4` external `$EDITOR` and `a` launching an interactive agent (`claude`/`agy`) from INSIDE `rat_salsa`: how does `rat_salsa` suspend/resume alternate screen + mouse capture + raw mode + Kitty flags cleanly without corrupting the terminal or leaking keystrokes?
   - `+simple` picker escalating to `vibe tree +full`: how does `vibe-wt`'s picker cleanly exit its own `ratatui` alternate screen BEFORE `WorkspaceApp` enters its own?
   - `Ctrl+W` is currently normalized to `Esc` in `workspace_tui/shell.rs:138`, and `Ctrl+Z` can suspend on non-raw terminals! Check keybinding collisions across `Tree`, `Files`, `Worktrees`, `Repos`, `Network`, `Contribute`, `Settings` (including Russian layout!).
2. **Async Directory Probing, Huge Directories & Cache Hazards:**
   - Directory with 10,000+ entries, slow NFS mount, unreadable permissions (`EACCES`), symlink loops pointing to `/`, non-UTF-8 Unix filenames, or huge `vibe.toml` (100 MB trap file!).
   - Race between `DirMetaCache` Phase A reading `family.json` while a concurrent `vwt` writer is updating it — ensure read-only never takes blocking write locks and tolerates missing/updating files cleanly!
   - Channel/timer starvation in `rat_salsa` if 500 probe responses arrive in one frame — batching & generation dropping!
3. **File Manager (`F5`/`F6`/`F7`/`F8`) Safety Hazards:**
   - Copying (`F5`) a directory into itself (`cp dir dir/sub`)!
   - Deleting (`F8`) a symlink vs target, or deleting a directory that IS or CONTAINS a registered Git worktree or `.git` common dir!
   - `F5` CoW copy (`vibe-reflink`) across volumes, symlinks, overwrite prompts, partial failures, and `fs-guard` / `vibe-safefs` compliance!
   - `F3` viewer opening a 2 GB binary file (must use bounded prefix read + binary detection!).
4. **Tight Line Budgets, Existing Golden Snapshots & Test Regressions:**
   - Check EXACT line counts of `crates/vibe-cli/src/main.rs` (**593 lines!!**), `workspace_tui/mod.rs` (**505 lines!**), `shell.rs` (396), `chrome.rs` (138), `tree/tui/theme/**`, `prefs/tui/**`!
   - Check EVERY existing test/golden that asserts exact tab numbers (`[1]..[5]`), chrome layout, `mcp_inventory`, or `Screen` enum exhaustiveness (`workspace_tui/*_tests.rs`, `tree/tui/goldens/*.snap.txt`, `cli_wt*.rs`)!

## Output Format
Write a sharp, ranked, line-cited Markdown report to `/data/git/vibevm/campaigns/vibe-files-and-shell-2026-12/audit/raw/cold-skeptic.md` with concrete mitigations for every Critical/High finding. Call `worker_done` with `reportPath`.

Placement: this machine (local), the user named it.
