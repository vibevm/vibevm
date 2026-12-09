# Mode 1 Baseline — `worktree-family-2026-12`

- **Repository:** `/data/git/vibevm`
- **Base Commit:** `f2d63c885faa915a045f78c95fa60803b8e76411` (local `main`, 5 unpushed commits ahead of `origin/main` `23e1176df`)
- **Workspace Crates in Scope:**
  - `crates/vibe-wt` (`#![deny(unsafe_code)]`, `default = ["tui", "jinja", "forge-http"]`, binary `vwt`)
  - `crates/vibe-cli` (binary `vibe`, flattens `vibe_wt::WtCommand` in `src/cli/wt.rs`)
- **Baseline Structural & Conform Rules:**
  - Every modified/new production `src/**` file and new integration test file strictly `< 600` lines.
  - `conform.toml` `ambient-env` rule: zero direct `std::env::var` reads outside `crates/vibe-wt/src/env.rs`.
  - `fs-guard` zero new violations / 0 stale entries.
  - Known untouched pre-existing noise: `crates/vibe-cli/src/commands/init/mod.rs:569` (Clippy), `crates/vibe-wt/src/ops_inspect/df.rs:3:11` (Windows unused import), `crates/vibe-app/tests/corporate_{fresh_slots,platform_options}.rs` (formatting drift).
- **Candidate Binaries at Baseline:**
  - `target/debug/vibe`: `sha256:ae99d15181bd9aea154625d45cb51b7a83c04f461d6db04914cbf394633173a8`
  - `target/debug/vwt`: `sha256:74ce726f075f2ab51197d304fa03cd15cab92a8ce92e51b7dba30baa1ce86886`
