# Mode 2 Plan — `exe-runner-launchers-2026-12`

**Contract:** [CONTRACT.md](file:///data/git/vibevm/campaigns/exe-runner-launchers-2026-12/CONTRACT.md)
**Baseline SHA:** `1c42a2dbdb84ffa20794ce1954128696a425bb06`

## Execution Waves & Dependency DAG

| Wave | Entry | Crate / Surface | Depends On | Parallelizable? |
|---|---|---|---|---|
| **W1** | [EXR-01](entries/EXR-01-stub-crate.md) | `crates/vibe-exe-runner` + root `Cargo.toml`/`conform.toml` | — | No (base stub) |
| **W1** | [EXR-02](entries/EXR-02-kit-crate.md) | `crates/vibe-exe-runner-kit` + root `Cargo.toml`/`conform.toml` | `EXR-01` | No (`build.rs` compiles `EXR-01`) |
| **W2** | [EXR-03](entries/EXR-03-core-manifest-config.md) | `crates/vibe-core` | `EXR-02` (or independent) | **Yes** with `EXR-04` |
| **W2** | [EXR-04](entries/EXR-04-wire-e8-schema.md) | `schemas/application/e8/` + `crates/vibe-wire` | — | **Yes** with `EXR-03` |
| **W3** | [EXR-05](entries/EXR-05-app-index-wrapper-step.md) | `crates/vibe-app` (`index`, `launch`, `steps`, `runners`) | `EXR-02`, `EXR-03`, `EXR-04` | No |
| **W3** | [EXR-06a](entries/EXR-06a-app-export-system.md) | `crates/vibe-app` (`export`, system-wide launchers, lifecycle refresh) | `EXR-05` | No (shared `vibe-app`) |
| **W3** | [EXR-06b](entries/EXR-06b-app-convert-proxies.md) | `crates/vibe-app` (`proxies` v2, `runners` convert/inspect/create) | `EXR-06a` | No (shared `vibe-app`) |
| **W4** | [EXR-07](entries/EXR-07-cli-proxy-runner.md) | `crates/vibe-cli` (`vibe-app-proxy` `/9`, `vibe app runner`, CLI flags) | `EXR-06b` | No |
| **W5** | [EXR-08](entries/EXR-08-cross-platform-verify.md) | Live verification: Linux + `base` (Win) + `flash` (macOS x64) + `wmac` (macOS ARM64) + full gates | `EXR-07` | Lead-driven verification |

## Global Engineering Invariants (All Entries)
1. **Zero `.unwrap()` / `.expect()`** in non-test `src/` of any `gated` crate (`vibe-exe-runner-kit`, `vibe-core`, `vibe-app`, `vibe-cli`).
2. **600-line file cap** on every `src/*.rs` file (keep hub files under 600 lines by creating dedicated submodules).
3. **Compiled doctests (`gated_pub_doctest`) & `specmark`:** `vibe-core` and `vibe-app` are in `conform.toml`'s `gated_pub_doctest` — every new `pub struct`, `pub enum`, or `pub fn` in those crates MUST include a compiled rustdoc example (`/// ``` ... ``` `). `vibe-exe-runner-kit` is `gated` and MUST cite valid existing anchors (`spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime`, `#proxy`) so `cargo xtask specmap` passes cleanly.
4. **Zero external OS tools:** no Apple `codesign`, no Xcode CLT, no WinAPI `BeginUpdateResourceW`/`rcedit`, no PowerShell `WScript.Shell` COM.
5. **Zero `DISTRIBUTIONS.json` breakage:** stub bytes are compiled via `$RUSTC` and gzip-embedded inside `vibe-exe-runner-kit`.
6. **100% `vibe 1.0.15` compatibility:** all new `vibe.toml`/`config.toml`/`site-profile.toml` fields are optional (`skip_serializing_if`), `vibe-app-exported/1` stays untouched (extra export runner receipts live in `applications/runners.toml`), and `index.json` stays on `/3..=8` whenever no installed launcher uses `env`/`system_launcher`.
7. **Lead Post-Steps after every landed wave:** `rustfmt --edition 2024 --check`, `cargo xtask specmap`, `cargo xtask fs-guard check`, `cargo xtask conform check`, targeted `cargo test`, clean Conventional Commit with ZERO `Co-authored-by`.
