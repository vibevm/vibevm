# Mode 1 Baseline — `exe-runner-launchers-2026-12`

**Date:** 2026-12-07
**Repository:** `/data/git/vibevm`
**Branch:** `main`
**Baseline SHA:** `1c42a2dbdb84ffa20794ce1954128696a425bb06` (`observed`)

## 1. Observed Baseline Tests (Local Linux `x86_64`)

| Suite | Command | Result | Status |
|---|---|---|---|
| `vibe-app` unit tests | `cargo test -p vibe-app --lib` | `363 passed; 0 failed; 2 ignored` (2.06s) | `observed` PASS |
| `vibe-app` integration tests | `cargo test -p vibe-app --tests` | `5 + 2 + 1 + 5 = 13 passed; 0 failed` | `observed` PASS |
| `vibe-core` app manifest tests | `cargo test -p vibe-core --lib manifest::package::application` | `7 passed; 0 failed` (0.00s) | `observed` PASS |
| `vibe-cli` MCP inventory tests | `cargo test -p vibe-cli --bin vibe mcp_inventory_tests` | `3 passed; 0 failed` (0.01s) | `observed` PASS |

## 2. Observed Cross-Platform Verification Hosts

All four target OS/architectures are reachable over passwordless SSH with active Rust toolchains (`observed`):

| Host | OS & Arch | Rust Toolchain | Role |
|---|---|---|---|
| local | Linux `x86_64` | workspace default | Primary dev, ELF runner, cross-platform PE/Mach-O/icon unit tests |
| `ssh base` | Windows NT `10.0.26300.0` (`x86_64`, PowerShell default) | `rustc 1.93.1 (01f6ddf75)` | Native PE Console/GUI `exe-runner`, embedded `.rsrc` icon, `.cmd <-> .exe` conversion, system launcher |
| `ssh flash` | macOS `15.7.7` (`24G720`, `x86_64` Intel) | `rustc 1.99.1 (58cf8f9c3)` | Native x64 Mach-O `exe-runner`, pure-Rust ad-hoc `LC_CODE_SIGNATURE`, `.app` bundle, system launcher |
| `ssh wmac` | macOS `27.2.1` (`26B131`, `arm64` Apple Silicon `ARM64_T8152`) | `rustc 1.100.1 (20ddd0171)` | Strict ARM64 kernel `LC_CODE_SIGNATURE` acceptance with ZERO Apple `codesign` tool |

## 3. Observed File-Length Budgets (`conform` 600-line cap in `src/`)

Key hub files already at or near the 600-line `conform` limit — new code MUST go into dedicated submodules/crates rather than appending to these hubs (`observed`):

| Lines | File | Note |
|---:|---|---|
| 600 | `crates/vibe-cli/src/commands/app/global.rs` | At cap — extract helper / submodule |
| 599 | `crates/vibe-cli/src/commands/app/display.rs` | At cap |
| 597 | `crates/vibe-core/src/site_profile.rs` | At cap — add submodule for launcher settings |
| 591 | `crates/vibe-core/src/manifest/package/application/validation.rs` | Near cap |
| 589 | `crates/vibe-cli/src/cli/app.rs` | Near cap — add `app_runner.rs` submodule |
| 580 | `crates/vibe-cli/src/commands/app.rs` | Near cap — add `commands/app/runner.rs` |
| 575 | `crates/vibe-cli/src/cli/pkg.rs` | Near cap |
| 570 | `crates/vibe-core/src/user_config.rs` | Near cap — add `user_config/launchers.rs` |
| 558 | `crates/vibe-app/src/index.rs` | Near cap |
| 551 | `crates/vibe-app/src/installer/mod.rs` | Near cap |
| 453 | `crates/vibe-core/src/manifest/package/application.rs` | Room for compact fields, keep validation in submodule |
| 414 | `crates/vibe-app/src/proxies.rs` | Room, prefer dedicated `exe_runner` / `runners` module |
| 400 | `crates/vibe-app/src/export/plan.rs` | Room, keep OS-specific emission clean |
| 358 | `crates/vibe-app/src/export.rs` | Room |
| 336 | `crates/vibe-app/src/export/entries.rs` | Room |

## 4. Observed Dependency & Distribution Baseline

- **Already direct in workspace `Cargo.toml`:** `sha2 = "0.10"`, `flate2 = "1"` (`zlib-rs`), `png = "0.18"`, `crc32fast = "1.5"`, `ring = "0.17"`.
- **Already locked in `Cargo.lock` (transitive, zero new crates):** `image = "0.25.10"` (with `png` feature already locked).
- **Not in `Cargo.lock`:** No external PE/Mach-O/ELF/icon/plist/codesign/SVG-rasterizer crates (`object`, `goblin`, `pelite`, `ico`, `icns`, `apple-codesign`, `resvg`, etc.).
- **Closed release manifest (`observed`):** `schemas/distribution/e1/aggregate_distribution_manifest.jtd.json:40-46` defines closed `DistributionComponentName = ["vibe", "vibe-index", "vibe-app-proxy"]`; `vibe <= 1.0.15` hard-fails `vibe self update` if a 4th component is added to `DISTRIBUTIONS.json`.
- **Current `vibe-app-proxy` debug binary:** 29 MB unstripped (`target/debug/vibe-app-proxy`), estimated ~1.2–2.5 MB release (`assumed`), vs ~360–550 KB raw / ~120–220 KB gzipped for a `std`-only `vibe-exe-runner` stub (`assumed`).
