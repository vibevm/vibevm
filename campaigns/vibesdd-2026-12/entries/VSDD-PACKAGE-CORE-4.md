# VSDD-PACKAGE-CORE-4

Planned at commit `017ef2917`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** The installed default process follows the native acceptance role when its file moves.

**Write.** `crates/vibe-cli/tests/vibesdd_custom_roles.rs`, `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-cli --test vibesdd_custom_roles process_follows_acceptance_role -- --exact`

**Depends on.** `VSDD-PACKAGE-CORE-1`

**Read first.**
- `crates/vibe-cli/tests/vibesdd_package/support.rs`: `init_package`, `registry`.
- `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml`: VIBESDD-PROCESS.
- `vibevm/vibespecs/common/PROP-088-authored-processes-gates-and-bootstrap.xml`: AUTHORED-PROCESS-PATTERNS, GATE-KINDS, PROCESS-STATUS-PROTOCOL.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-PROCESS`. Status: VIBESDD-PROCESS becomes impl/done in this entry.

**Decisions already made.**
- Test 0 lines, PROP-091 33 lines at planning commit; target 90 changed lines. Test-only Rust, `specmark::scope!` first, verifies edge to VIBESDD-PROCESS. No src growth, public items, implements changes or production unwrap/expect; cargo fmt, clippy -D warnings, 600-line src limit, existing doctests; lead regenerates specmap.json.

**Tests and steps.**
1. In `process_follows_acceptance_role` include `#[path = "vibesdd_package/support.rs"] mod support;`, initialize with `init_package(&registry())`, retain tempdir and use its scratch `vibe()`. Assert consumer `[project].process` is `vibesdd`. Create `change new --title First --id chg-0123456789abcdef0123456789abcdef` without change-level process selection. Fill the intent and acceptance role files with `# Intent\nReturn one receipt.\n` and `# Acceptance\nOne receipt is returned.\n`; no delta, work row or question.
2. Call `--json process status --change chg-0123456789abcdef0123456789abcdef`. Assert process `vibesdd`, protocol `vibe-process-status/2`, ordered artifact id/state pairs `intent/done,acceptance/done,delta/ready,work/ready` and gates `no-open-questions/not-applicable,non-empty-artifact/satisfied,pins-fresh/not-applicable`. Move just acceptance to `criteria.md`, change only its role path in `change.toml`, rerun. Require the same state and gate pairs, acceptance files exactly `["criteria.md"]` and work files empty. No manual edit to the project process setting.
3. Promote only the VIBESDD-PROCESS opening tag from `spec/done` to `impl/done` in PROP-091.

**Not in this entry.** No new process machinery, sample tests or changes to the first-fold smoke.

Entries that write `vibevm/vibespecs/common/PROP-091-vibesdd-flow-package.xml` run one after another.
