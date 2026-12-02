# VSDD-PACKAGE-CORE-0

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The locally compiled vibe reports version 1.0.14 before the offline package installation and trials.

**Write.** `Cargo.toml`, `Cargo.lock`, `crates/vibe-cli/tests/vibesdd_local_version.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_local_version local_binary_meets_flow_floor -- --exact`

**Depends on.** none

**Read first.**
- `Cargo.toml`: `[workspace.package]`.
- `Cargo.lock`: workspace member versions, not registry source revisions.
- `crates/vibe-cli/Cargo.toml`: `version.workspace`.
- `crates/vibe-cli/src/cli.rs`: Clap `version = env!("CARGO_PKG_VERSION")`.
- `crates/vibe-test-support/src/lib.rs`: `UserScratch::vibe`.
- `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml`: VIBESDD-MANIFEST.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-MANIFEST`. Prerequisite only; no status change.

**Decisions already made.**
- Local alignment only. Cargo.toml is 363 lines, Cargo.lock 8596 (generated), the new test 0. No production code, dependency upgrades, publication or push. Keep other manifest coordinates and source checksums intact. No change to public APIs, doctests, implements coverage or the 600-line src budget; cargo fmt and clippy -D warnings; lead regenerates specmap.json.

**Tests and steps.**
1. Create `local_binary_meets_flow_floor` with `#[test]`, `specmark::scope!` first and a verifies edge to VIBESDD-MANIFEST. Run `UserScratch::new().vibe().arg("--version")`, assert exit 0, parse its sole stdout line as `vibe <semver>`, compare to this build's `env!("CARGO_PKG_VERSION")`, and require the parsed version >= 1.0.14. For this 1.0.14 workspace build require the literal line `vibe 1.0.14`; later compatible releases need not masquerade as 1.0.14. This test must fail on the 1.0.13 binary.
2. If `[workspace.package].version` is still `"1.0.13"`, change only that field to `"1.0.14"`; leave an already-aligned 1.0.14 alone. Build/test offline, allowing Cargo to refresh only the affected local member entries in the existing lockfile. Confirm the freshly built binary prints exactly `vibe 1.0.14` for this milestone. No env override, shim, mock or lowering of package compatibility.

**Not in this entry.** No release, tag, package publication, host installation or change to the registry.

Entries that write `Cargo.toml`, `Cargo.lock` run one after another.
