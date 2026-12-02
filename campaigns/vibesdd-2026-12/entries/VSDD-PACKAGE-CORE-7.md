# VSDD-PACKAGE-CORE-7

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Offline initialization warns about the missing planning flow and leaves native changes usable with the hard dependency closure installed.

**Write.** `crates/vibe-cli/tests/vibesdd_weak_dependency.rs`, `crates/vibe-cli/tests/vibesdd_package/reduced.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_weak_dependency missing_planning_flow_warns_and_skips -- --exact`

**Depends on.** `VSDD-PACKAGE-CORE-6`

**Read first.**
- `crates/vibe-cli/tests/vibesdd_package/support.rs`: `init_package`, `registry`.
- `crates/vibe-cli/src/commands/install/events.rs`: `recommendation_skipped`.
- `vibevm/vibepacks/org.vibevm.world/git-practices/v1.0.13/vibe.toml`: exact hard requirements.
- `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml`: VIBESDD-DEPENDENCIES.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-DEPENDENCIES`. Partial verification; SKILLS-5 owns the status when the absent-flow instructions ship.

**Decisions already made.**
- Two new test files, 0 lines; target 120. `specmark::scope!` first; test verifies VIBESDD-DEPENDENCIES. No production unwrap/expect, public library item, new dependency or src growth. Cargo fmt, clippy -D warnings, 600-line src limit, existing doctests and implements coverage; lead regenerates specmap.json.

**Tests and steps.**
1. In `reduced.rs` define `pub(super) fn reduced_registry() -> tempfile::TempDir`. From `super::support::registry()` copy the canonical `org.vibevm.world` version directories for `vibesdd/v1.0.14`, `git-practices/v1.0.13`, `git-conventional-commits/v1.0.13`, `git-atomic-commits/v1.0.13`, `git-autonomy/v1.0.13` and `git-attribution-policy/v1.0.13` with relative layout preserved. Do not copy multi-user-planning, registry caches or any host settings.
2. In `missing_planning_flow_warns_and_skips` import `support` and `reduced` via their `vibesdd_package/` module paths. Hold the reduced registry and call `support::init_package(reg.path())`. Require init success, and a single skip warning line in captured diagnostics naming `org.vibevm.world/multi-user-planning` before `not installed`, then `recommended by`, `org.vibevm.world/vibesdd` and a nonempty reason. Do not use `--no-recommends`: the missing slot must cause the warning. Verify installed lock pins and actual slots for all six packages, and no lock row or slot for planning.
3. Run `change new --title First --id chg-33333333333333333333333333333333` in that consumer; confirm the local change exists with no origins. This test needs no private steward fixture. Retain the reduced registry helper for SKILLS-5, not for each normal first fold.

**Not in this entry.** No dependency solver changes, status promotion or projection of the unfinished adopt skill.
