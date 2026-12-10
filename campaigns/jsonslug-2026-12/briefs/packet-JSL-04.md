##subagent-quiet-clause

# Mode 3 Execution Packet — `JSL-04` (Distribution Wire Schema via `codegen`, Exhaustive CLI Match Sync, Native Dist Producer & Bootstrap Validation)

You are executing **Wave 4 (`JSL-04`)** of Cycle D1 (`jsonslug-2026-12`) on branch `jsl/JSL-04` rooted at `14094cabbea1934ab941011dfa2a91a880670ee8`.

## Required Reading (Read Only What Is Listed)
1. `/data/git/vibevm/campaigns/jsonslug-2026-12/CONTRACT.md` (Sections 5 and 6)
2. `/data/git/vibevm/campaigns/jsonslug-2026-12/entries/JSL-04.md`
3. Your permitted write files below, plus read-only inspection of `formats/REGISTRY.toml` (around `aggregate_distribution_manifest`) and `xtask/src/dist/build/version_verify.rs`

## Permitted Write Area (Edit ONLY These Files)
- `schemas/distribution/e1/aggregate_distribution_manifest.jtd.json`
- `crates/vibe-wire/src/generated/distribution/e1/aggregate_distribution_manifest/mod.rs` (REGENERATED ONLY via `cargo xtask codegen`, NEVER hand-edited!)
- `crates/vibe-wire/src/behaviour/release_manifest.rs`
- `crates/vibe-wire/src/behaviour/release_manifest/validation.rs`
- `crates/vibe-wire/src/behaviour/release_manifest/error.rs`
- `xtask/src/dist/build.rs`
- `xtask/src/dist/build/components.rs` (NEW — extracted from `build.rs` so `build.rs < 600` lines!)
- `xtask/src/dist/build/tests.rs`
- `xtask/src/dist/release/tests.rs`
- `crates/vibe-bootstrap/tests/validation.rs`
- `crates/vibe-cli/src/commands/vvm/store_names.rs`
- `crates/vibe-cli/src/commands/vvm/store.rs`
- `crates/vibe-cli/src/commands/vvm/bundle/archive.rs`
- `crates/vibe-cli/src/commands/vvm/bundle/unpacked.rs`

## Detailed Deliverables
1. **Canonical JTD Schema & Codegen (`vibe-wire`):**
   - Edit `schemas/distribution/e1/aggregate_distribution_manifest.jtd.json` to add `"jsonslug"` to `DistributionComponentName`.
   - Run `cargo xtask codegen` to regenerate `crates/vibe-wire/src/generated/distribution/e1/aggregate_distribution_manifest/mod.rs` (and verify a second `cargo xtask check-codegen` has zero drift!).
   - Update `crates/vibe-wire/src/behaviour/release_manifest.rs`, `validation.rs`, and `error.rs`:
     - Map `DistributionComponentName::Jsonslug => "jsonslug"`.
     - Preserve exact historical 2-component (`{vibe, vibe-index}`), 3-component (`+vibe-app-proxy`), and 4-component (`+vwt`) sets!
     - Accept exact 5-component set (`+jsonslug` ONLY on top of all 4 historical members) with canonical lexicographic ordering (`jsonslug`, `vibe`, `vibe-app-proxy`, `vibe-index`, `vwt`).
     - Add a negative unit test proving a 4- or 5-component set where `jsonslug` substitutes for a missing historical member (e.g., missing `vwt` or `vibe-app-proxy`) is REJECTED (`H13`)!
     - Keep `release_manifest.rs` strictly `< 600` physical lines!
2. **Migrate Exhaustive CLI `DistributionComponentName` Matches (Keeping `vibe-cli` 100% Green!):**
   - In `crates/vibe-cli/src/commands/vvm/store_names.rs`: add `pub const JSONSLUG_BINARY_NAME: &str = if cfg!(windows) { "jsonslug.exe" } else { "jsonslug" };` and a shared helper mapping `DistributionComponentName` → platform basename so `archive.rs` (596 lines!), `unpacked.rs`, and `store.rs` stay strictly `< 600` lines with zero duplication!
   - Update the three exhaustive matches in `vvm/store.rs`, `vvm/bundle/archive.rs`, and `vvm/bundle/unpacked.rs` cleanly (do NOT hide behind a wildcard `_`!).
   - Do **NOT** touch `crates/vibe-cli/src/main.rs` or `crates/vibe-cli/src/commands/vvm/bundle.rs`!
3. **Native Dist Producer & Bootstrap Validation (`xtask/src/dist/**` & `vibe-bootstrap/tests/validation.rs`):**
   - Extract component catalog/selection logic from `xtask/src/dist/build.rs` (594 lines!) into `xtask/src/dist/build/components.rs` so `build.rs` stays well `< 600` lines!
   - Add `jsonslug` package to `xtask/src/dist/build` (`-p jsonslug`, exact artifact selection, `--version` probe expecting `jsonslug <workspace-version>`, ZIP staging & SHA-256 digest).
   - Update `xtask/src/dist/build/tests.rs` and `xtask/src/dist/release/tests.rs` (keep `release/tests.rs < 600` lines — split helper if needed!).
   - Update `crates/vibe-bootstrap/tests/validation.rs` to verify a 5-component bundle WITH `jsonslug` while keeping historical 2/3/4-component fixtures passing!

## Hard Constraints
- Every added/modified `.rs` file (including tests!) MUST be strictly **`< 600` physical lines**.
- Do NOT touch `crates/vibe-cli/src/main.rs` or `crates/vibe-cli/src/commands/vvm/bundle.rs`.
- Zero `Co-authored-by` or AI/tool attribution. Do NOT `git push`.

## Mandatory Verification Gates (Run ALL Before Committing Locally on `jsl/JSL-04`)
1. `rustfmt --edition 2024 --check` on every added/modified `.rs` file.
2. `cargo xtask check-codegen`
3. `cargo test -p vibe-wire`
4. `cargo test -p vibe-bootstrap`
5. `cargo test -p xtask`
6. `cargo check -p vibe-cli --bin vibe`
7. `git diff --exit-code 3cf76c1b2 -- crates/vibe-cli/src/main.rs crates/vibe-cli/src/commands/vvm/bundle.rs`
8. `set -euo pipefail; FG=$(cargo xtask fs-guard check); printf '%s\n' "$FG"; printf '%s\n' "$FG" | grep -E '; 0 stale\)'`
9. `cargo xtask conform check` (verify `0 new`).
10. `wc -l` on every added/modified `.rs` file (verify ALL `< 600` and report exact final line counts in your completion message!).

Commit cleanly on `jsl/JSL-04` with a Conventional Commit message (no `Co-authored-by`, no push) and report exact commit hash, line counts, and gate results.

Placement: this machine (local), the user named it.
