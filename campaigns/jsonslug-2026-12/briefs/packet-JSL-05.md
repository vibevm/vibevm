##subagent-quiet-clause

# Mode 3 Execution Packet — `JSL-05` (VVM Packaging, Shims, Provenance & End-to-End `vvm` Tests)

You are executing **Wave 5 (`JSL-05`)** of Cycle D1 (`jsonslug-2026-12`) on branch `jsl/JSL-05` rooted at `37c3c99e2a78917cf85e0bc50ff2285c3008da20`.

## Required Reading (Read Only What Is Listed)
1. `/data/git/vibevm/campaigns/jsonslug-2026-12/CONTRACT.md` (Sections 5 and 6)
2. `/data/git/vibevm/campaigns/jsonslug-2026-12/entries/JSL-05.md`
3. Your permitted write files below, plus read-only inspection of `crates/vibe-cli/src/commands/vvm/{store_names.rs,bundle/archive.rs,bundle/unpacked.rs,remove_payload.rs}`.

## Permitted Write Area (Edit ONLY These Files)
- `crates/vibe-cli/src/cli/vvm.rs`
- `crates/vibe-cli/src/commands/vvm/store.rs`
- `crates/vibe-cli/src/commands/vvm/store_tests.rs`
- `crates/vibe-cli/src/commands/vvm/builder.rs`
- `crates/vibe-cli/src/commands/vvm/install.rs`
- `crates/vibe-cli/src/commands/vvm/install/freshness/tests.rs`
- `crates/vibe-cli/src/commands/vvm/import.rs`
- `crates/vibe-cli/src/commands/vvm/import_tests.rs`
- `crates/vibe-cli/src/commands/vvm/placer.rs`
- `crates/vibe-cli/src/commands/vvm/placer_integrity.rs`
- `crates/vibe-cli/src/commands/vvm/placer_tests.rs`
- `crates/vibe-cli/src/commands/vvm/env_shim.rs`
- `crates/vibe-cli/src/commands/vvm/env_tests.rs`
- `crates/vibe-cli/src/commands/vvm/error.rs`
- `crates/vibe-cli/src/commands/vvm/provenance.rs`
- `crates/vibe-cli/src/commands/vvm/provenance/which.rs` (NEW — extracted from `provenance.rs` so `provenance.rs < 600` lines!)
- `crates/vibe-cli/src/commands/vvm/remove_tests.rs`
- `crates/vibe-cli/src/commands/vvm/bundle/tests.rs`
- `crates/vibe-cli/src/commands/vvm/bundle/integrity_tests.rs`
- `crates/vibe-cli/tests/vvm.rs`

## Detailed Deliverables
1. **Extract `vvm/provenance/which.rs` (Keeping `provenance.rs < 600` Lines!):**
   - Move `which_resolution` and member checking from `provenance.rs` (currently 598 lines!) into `provenance/which.rs` (`specmark::scope!` matching `provenance.rs`), then add `"jsonslug"` support for both source-sibling and stored-instance resolution.
2. **Wire `jsonslug` Through VVM Builder, Install, Import, Placer, Shims & Help:**
   - `vvm/builder.rs`: add `jsonslug` package build, exact emitted artifact selection, progress, and builder result field (preserving historical source behavior cleanly; never guessing `target/release` paths!).
   - `vvm/install.rs` + `vvm/placer.rs` + `vvm/placer_integrity.rs`: place `jsonslug` into `bin/`, always hash essential executables, preserve legacy 2/3/4-component & bare-import optional sibling shapes alongside the complete 5-component source shape!
   - `vvm/import.rs`: handle optional `jsonslug` sibling on bare import with clean missing-component warning (not unconditional file ownership).
   - `vvm/env_shim.rs`: add `("jsonslug", JSONSLUG_BINARY_NAME)` shim pair on POSIX and Windows `.cmd`, preserving foreign shims and ownership preflight; switching active version to an older instance lacking `jsonslug` MUST emit a clean missing-member diagnostic instead of executing a newer leftover!
   - `vvm/error.rs` and `cli/vvm.rs`: list `jsonslug` in `which` help and remediation strings.
   - Clean up any unused helper warning in `vvm/store.rs` if introduced by Wave 4, keeping `vvm/store.rs` & `vvm/install.rs` strictly `< 600` lines!
3. **Comprehensive Unit & Real-Binary Integration Tests:**
   - Update `store_tests.rs`, `install/freshness/tests.rs`, `import_tests.rs`, `placer_tests.rs`, `env_tests.rs`, `remove_tests.rs`, `bundle/tests.rs`, `bundle/integrity_tests.rs` (keep historical 2/3/4 specimens passing alongside 5-component fixtures, tamper detection, and unowned file rejection!).
   - Update `crates/vibe-cli/tests/vvm.rs` to include `jsonslug` in the fixture workspace AND actually execute the installed active `jsonslug` shim (`--version`), not just `is_file()`!

## Hard Constraints
- Every added/modified `.rs` file (including tests!) MUST be strictly **`< 600` physical lines**.
- Do NOT touch `crates/vibe-cli/src/main.rs` or `crates/vibe-cli/src/commands/vvm/bundle.rs`.
- Zero `Co-authored-by` or AI/tool attribution. Do NOT `git push`.

## Mandatory Verification Gates (Run ALL Before Committing Locally on `jsl/JSL-05`)
1. `rustfmt --edition 2024 --check` on every added/modified `.rs` file.
2. `TMPDIR=/tmp cargo test -p vibe-cli --bin vibe vvm`
3. `TMPDIR=/tmp cargo test -p vibe-cli --test vvm`
4. `cargo check -p vibe-cli --all-targets`
5. `git diff --exit-code 3cf76c1b2 -- crates/vibe-cli/src/main.rs crates/vibe-cli/src/commands/vvm/bundle.rs`
6. `set -euo pipefail; FG=$(cargo xtask fs-guard check); printf '%s\n' "$FG"; printf '%s\n' "$FG" | grep -E '; 0 stale\)'`
7. `cargo xtask conform check` (verify `0 new`).
8. `wc -l` on every added/modified `.rs` file (verify ALL `< 600` and report exact final line counts in your completion message!).

Commit cleanly on `jsl/JSL-05` with a Conventional Commit message (no `Co-authored-by`, no push) and report exact commit hash, line counts, and gate results.

Placement: this machine (local), the user named it.
