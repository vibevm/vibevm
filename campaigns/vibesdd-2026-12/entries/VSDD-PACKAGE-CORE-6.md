# VSDD-PACKAGE-CORE-6

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Rebootstrapping the installed flow reports the existing starter without overwriting it.

**Write.** `crates/vibe-cli/tests/vibesdd_bootstrap_collision.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_bootstrap_collision starter_collision_preserves_bytes -- --exact`

**Depends on.** `VSDD-PACKAGE-CORE-5`

**Read first.**
- `crates/vibe-cli/tests/vibesdd_package/support.rs`: `init_package`, `registry`.
- `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`: FLOW-BOOTSTRAP-REPORT, INIT-FROM-FLOW.
- `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml`: VIBESDD-BOOTSTRAP.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-BOOTSTRAP`. Partial verification; SKILLS-6 owns the status.

**Decisions already made.**
- New test 0 lines; target 75. `specmark::scope!` first; verifies edge to VIBESDD-BOOTSTRAP. No public items, production unwrap/expect, implements changes or src growth. Cargo fmt, clippy -D warnings, 600-line src limit, existing doctests; lead regenerates specmap.json.

**Tests and steps.**
1. In `starter_collision_preserves_bytes` import the support module by path and retain `init_package(&registry())`. Set the consumer starter title to `Consumer-owned principles`, with unique bytes distinct from the installed template. Save its bytes.
2. In that consumer run `--json flow bootstrap org.vibevm.world/vibesdd --plan-only` then `--json flow bootstrap org.vibevm.world/vibesdd`. Parse one `vibe-flow-bootstrap/1` object per run. Both must identify exactly `bootstrap/principles.xml` → `vibevm/vibespecs/principles.xml` with `state=exists`; require exit 0 / `outcome=planned` with no error code, then exit 1 / `outcome=refused` and `code=target-exists`. Compare the saved bytes after each invocation.
3. In a separate scratch staging directory precreate only `demo/vibevm/vibespecs/principles.xml` with those consumer bytes, no project manifest. Run the same offline init argv as the helper, expecting exit 1 and `target-exists` instead of a successful second installation; assert existing starter bytes unchanged. The scaffold and installed slot may remain.

**Not in this entry.** No mutation of package sources, collision handling changes, or early BOOTSTRAP promotion.
