# Mode 2 Plan (Post-Gate F Revised) — Cycle B: `vibe-files-and-shell-2026-12`

- **Campaign:** `vibe-files-and-shell-2026-12`
- **VibeSDD Change:** `chg-cc18aa0206f4d174c3e5ecd1c12a4a43` (`vibevm/vibespecs/changes/chg-cc18aa0206f4d174c3e5ecd1c12a4a43/`)
- **Frozen Contract:** [CONTRACT.md](CONTRACT.md)
- **Triage:** [audit/TRIAGE.md](audit/TRIAGE.md)
- **Gate F Review:** [audit/raw/gate-f-review.md](audit/raw/gate-f-review.md) (all 7 blockers resolved below)

## Execution DAG (100% Green Workspace Compilation at Every Commit, Strict `< 600`-Line / `< 450`-Line `file_manager` Budget)

```text
Wave 0 (Coordinator): VFS-00 (PROP-074 #WORKTREE-TUI-FILES-AND-SHELL spec/plan anchor — accepted bc11eb04c)
    │
    ▼
Wave 1:  VFS-01 (crates/vibe-wt + host/test HostHooks literals: no-follow-at-open bounded 1 MiB FamilyStore read+write cap, PickerOutcome::OpenFull + [F]/Ctrl+Shift+Z + Kitty guard, HostHooks.open_full, vwt +full/+zen/+simple/--default-mode forwarding)
    │
    ▼
Wave 2:  VFS-02 (PROP-037 all 7 palettes Role::VibeOrange + 8-hue rainbow + OKLCH shades + monochrome + rich/ASCII glyphs; unified vibe.ui.default_mode & vibe.worktrees.* schema + fallible L1 CLI setter + [7] Prefs Worktrees group)
    │
    ▼
Wave 3:  VFS-03 (WorkspaceApp 7-tab Screen::ORDER, ShellMode::{Full,Zen} + single guarded navigate(target, NavIntent) + EN/RU keymaps, backward-compatible run/run_at/run_with_tree + mode-aware siblings, ForegroundRequest::{Login,Editor,Agent}, DirMetaCache + two-phase AsyncDirProber, [2] Worktrees bridge)
    │
    ▼
Wave 4:  VFS-04 (Encapsulated FileManagerWidget SinglePane+DualPane MC + F3–F8 CoW/safe-delete/worktree-guard + [3] Files + cli.rs/files.rs/Command::Files 1-line main.rs arm + vibe files/tree/wt +full/+zen/+simple/--default-mode CLI + open_full handoff)
    │
    ▼
Wave 5 (Coordinator): VFS-05 (cargo build --bin vibe --bin vwt, promote PROP-074 #WORKTREE-TUI-FILES-AND-SHELL / WORKTREE-TUI-FILES-AND-SHELL-SPEC to impl/done + PROP-037 update, specmap, vibe check, Windows GNU cross-check, fs-guard, conform, live CLI/headless verification, VERIFICATION-REPORT.md)
```

## Entry Registry (Wave-Specific `vfs1_`..`vfs4_` Witnesses + Per-Wave `fs-guard` / `conform` / 3-Way Compile)

| Entry | Wave | Depends On | Write Area | Bounded Witness + 3-Way Compile + Structural Gates | State |
|---|---|---|---|---|---|
| `VFS-00` | 0 | — | `vibevm/vibespecs/common/PROP-074-user-project.xml` | `target/debug/vibe check` | `accepted bc11eb04c` |
| [VFS-01](entries/VFS-01.md) | 1 | `VFS-00` | `crates/vibe-wt/src/family/store.rs`, `crates/vibe-wt/src/picker/**`, `crates/vibe-wt/src/cli/{mod.rs,dispatch.rs,dispatch/selection.rs,agent_forward.rs}`, `crates/vibe-wt/src/main.rs`, `crates/vibe-wt/tests/{standalone_dispatch.rs,vfs_picker_and_store.rs}`, `crates/vibe-cli/src/commands/wt/{mod.rs,agent.rs}` | `bash tools/cargo-test-ran.sh -p vibe-wt --lib vfs1_ && bash tools/cargo-test-ran.sh -p vibe-wt --no-default-features --lib vfs1_ && bash tools/cargo-test-ran.sh -p vibe-wt --test vfs_picker_and_store vfs1_ && cargo test -p vibe-wt && cargo test -p vibe-wt --no-default-features && cargo check -p vibe-cli --bin vibe && cargo xtask fs-guard check && cargo xtask conform check` | `accepted b37b8b05d` |
| [VFS-02](entries/VFS-02.md) | 2 | `VFS-01` | `crates/vibe-cli/src/commands/tree/tui/theme/**`, `crates/vibe-cli/src/commands/tree/tui/settings.rs`, `crates/vibe-cli/src/commands/tree/tui/settings/**`, `crates/vibe-cli/src/commands/prefs/tui/**`, `crates/vibe-cli/src/commands/prefs/mod.rs` | `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe vfs2_ && bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe tree::tui::snapshot && bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe prefs::tui && cargo check -p vibe-wt && cargo check -p vibe-wt --no-default-features && cargo check -p vibe-cli --bin vibe && cargo xtask fs-guard check && cargo xtask conform check` | `accepted 751c207f0` |
| [VFS-03](entries/VFS-03.md) | 3 | `VFS-02` | `crates/vibe-cli/src/commands/workspace_tui/**`, `crates/vibe-cli/src/commands/prefs/tui/spot_render.rs` | `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe workspace_tui && bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe vfs3_ && cargo check -p vibe-wt && cargo check -p vibe-wt --no-default-features && cargo check -p vibe-cli --bin vibe && cargo xtask fs-guard check && cargo xtask conform check` | `accepted 432030021` |
| [VFS-04](entries/VFS-04.md) | 4 | `VFS-03` | `crates/vibe-cli/src/main.rs`, `crates/vibe-cli/src/cli.rs`, `crates/vibe-cli/src/cli/{command.rs,inspect.rs,wt.rs,files.rs,mcp_inventory_tests.rs}`, `crates/vibe-cli/src/command_progress.rs`, `crates/vibe-cli/src/commands/{mod.rs,files.rs}`, `crates/vibe-cli/src/commands/tree/mod.rs`, `crates/vibe-cli/src/commands/wt/mod.rs`, `crates/vibe-cli/src/commands/workspace_tui/**`, `crates/vibe-cli/tests/cli_wt_files.rs` | `bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe mcp_inventory && bash tools/cargo-test-ran.sh -p vibe-cli --bin vibe vfs4_ && bash tools/cargo-test-ran.sh -p vibe-cli --test cli_wt_files vfs4_ && cargo test -p vibe-cli --test cli_wt_files --test cli_wt_family --test cli_wt_agent --test cli_wt_parity && cargo check -p vibe-wt && cargo check -p vibe-wt --no-default-features && cargo check -p vibe-cli --bin vibe && cargo xtask fs-guard check && cargo xtask conform check` | `accepted c7a36138a` |
| [VFS-05](entries/VFS-05.md) | 5 | `VFS-04` | `vibevm/vibespecs/common/PROP-074-user-project.xml`, `vibevm/vibespecs/modules/vibe-cli/PROP-037-tree-tui.xml`, `specmap.json`, `campaigns/vibe-files-and-shell-2026-12/VERIFICATION-REPORT.md` | `cargo build --bin vibe --bin vwt`, `cargo xtask specmap`, `target/debug/vibe check`, Windows GNU cross-check, `fs-guard`, `conform`, live CLI/headless checks (`vibe files --help`, `vibe tree --default-mode`, `vwt +full`, `DirMetaCache` Phase A on `/data/git/vibevm`) | `accepted` |
