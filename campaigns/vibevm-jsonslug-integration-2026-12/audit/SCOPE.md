# Scope — Cycle D2 (`vibevm-jsonslug-integration-2026-12`)

## In Scope
- `crates/jsonslug` (ONLY narrow additive/ergonomic library fixes if Mode 1 proves a genuine blocker — e.g. repo-directory privacy policy or ergonomic Rust client helpers; MUST keep zero `vibe-*` dependencies!)
- `crates/vibe-wt` (`Cargo.toml`, `src/family/**`, `src/cli/**`, `src/ops_{switch,remove,merge,inspect}.rs`, `tests/**`)
- `crates/vibe-cli` (`Cargo.toml`, `src/cli/{wt.rs,mcp_inventory_tests.rs}`, `src/commands/wt/**`, `src/commands/workspace_tui/{tui_store/**,dir_prober/**,worktrees/**,search_*.rs,shell.rs,mod.rs}`, `tests/**`)
- `vibevm/vibespecs/common/PROP-074-user-project.xml`, `vibevm/vibespecs/changes/chg-e5638cf4da759ad2cecd087d9fa73c15/**`, `specmap.json`, `campaigns/vibevm-jsonslug-integration-2026-12/**`

## Out of Scope
- Changing `jsonslug` wire protocol or 5-component distribution manifest (settled in Cycle D1).
- Altering `vibe-wt`'s 6 destructive safety gates, 3-state dirty transfer algorithm, or protected child hydration contract.
- Editing `crates/vibe-cli/src/main.rs` or `crates/vibe-cli/src/commands/vvm/bundle.rs`.
- Pushing to remote or mirroring packages.
