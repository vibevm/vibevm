# Baseline — Cycle D2 (`vibevm-jsonslug-integration-2026-12`)

- **Pinned Commit (`D2-00`):** `8bc85bde792b1e22c314c227f1d94edb3689ed7a` (`8bc85bde7`)
- **Branch:** `main`
- **VibeSDD Change:** `chg-e5638cf4da759ad2cecd087d9fa73c15`
- **Completed Predecessors on `main`:**
  - `a049e2049`: Unified wt agent, Cycle A Worktree Family, Cycle B Files/Shell/Theme, Cycle C Dual-Pane Worktrees TUI/Cross-Nav/`+wtui`
  - `abed50cf4`: Cycle D1 `jsonslug-2026-12` (`crates/jsonslug`, `jsonslug` CLI, 5-component distribution, VVM shims, UPG `0775` & CLI bracketed path fixes)
- **Known Existing Env Notes:**
  - `workspace_tui` tests require `TMPDIR=/tmp`.
  - `vibe-cli --test vvm` requires `env -u NO_COLOR -u VIBE_PLAIN LANG=C.UTF-8 TERM=xterm-256color TMPDIR=/tmp`.
  - `crates/vibe-cli/src/commands/init/mod.rs:569` has a pre-existing untouched Clippy warning (`needless_borrows_for_generic_args`).
