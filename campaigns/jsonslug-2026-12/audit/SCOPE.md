# Mode 1 Scope — Cycle D1 (`jsonslug-2026-12`)

## In Scope
- `Cargo.toml` (workspace members + `rusqlite`, `jaq-core`, `jaq-std`, `jaq-json` workspace deps)
- `crates/jsonslug/**` (NEW standalone crate + `jsonslug` binary; ZERO `vibe-*` dependencies!)
- `conform.toml` and `xtask/src/fs_guard.rs` / `xtask/src/specmap/` (exact policy/gate wiring for the new crate)
- Distribution & shim packaging for `jsonslug` alongside `vibe` and `vwt`:
  - `crates/vibe-wire/**` (`DistributionComponentName` / release manifest)
  - `crates/vibe-bootstrap/**` (distribution validation)
  - `crates/vibe-cli/src/commands/vvm/{builder.rs,env_shim.rs,provenance.rs,store_names.rs,bundle/**}`
  - `crates/vibe-cli/tests/vvm.rs`
  - Optional embedded daemon fallback hook in `vibe-cli` if sibling `jsonslug` binary is absent (evaluate in Scout 2!)

## Out of Scope for Cycle D1 (Deferred cleanly to Cycle D2)
- Migrating `vibe-wt::family::FamilyStore` or adding `vwt syncdb`
- Migrating `workspace_tui::DirMetaCache` or `F1` Search Everywhere onto `jsonslug`
- Touching `crates/vibe-cli/src/main.rs` unless a minimal subcommand is strictly required (keep `< 600` lines!)
