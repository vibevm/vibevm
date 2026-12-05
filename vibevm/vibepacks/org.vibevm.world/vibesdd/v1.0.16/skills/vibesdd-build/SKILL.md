---
name: vibesdd-build
description: Choose a ready caller-visible change and report what its named test observed.
---

## Resume
Read intent, acceptance, retained work and current diff. Run `vibe change check ID` and `vibe process status --change ID --with-gates`. Reconcile actual code, tests and outstanding tasks. A satisfied gate can establish that a document exists; it cannot tell you whether a caller gets the promised result. Do not edit baseline units directly.

## Choose a ready slice
If the caller authorized a plan bound to this project and goal, it owns scheduling. Otherwise work from the retained change; do not look for a private plan. No predecessors means you may consider an item, not that it is ready. Name any missing decision, usable fixture, access or human witness. Select an independently ready item within the authorized scope, or stop if there is none.

For example, publishing receipt totals has no predecessor, but the auditor has not supplied the reporting fixture: leave totals blocked. The independent receipt limit is ready: the issuer calls `receipts::issue` four times and must see three receipts followed by a refusal. The expected fourth response comes from acceptance, not from asking the implementation what it returns. Change only the issuance path and its named regression; do not build the reporting fixture. For an incompatible transition, demonstrate old and new paths coexisting and qualify each consumer against its required behavior before retiring the old path.

## Observe the behavior
Use the [native evidence recipe](references/evidence.md) to link the test to the exact requirement and record the actual case on clean revisions. Predict the old caller-visible mismatch before running. If the conforming baseline already passes this witness, report it as satisfied; never break it to manufacture red. Otherwise change only the cause, then run the same case on the correction. Report observed pass/fail/filtered counts separately from the mapped edges and per-address coverage states.

## Diagnose an unexpected result
Keep the redacted input, expected and actual output, full revision, environment (target, toolchain and relevant configuration), run log and whether it repeats. For example, a fourth receipt could mean the limit comparison admits four or the caller resets its count. Hold input and revision fixed, change only the caller to reuse one counter, and predict: a fourth receipt still issued points to the comparison; refusal points to caller state. Record that prediction before the diagnostic rerun. A setup error or unrelated assertion does not establish the predicted regression. Stop for missing access, an undecidable result or a fix outside scope; do not weaken the assertion or repeatedly retry an unexplained failure.

## Discover capabilities without running them
Keep the [read-only inventory and binding](references/evidence.md#capability-inventory) separate from the behavior report. A selected verifier describes what could run. Only build authority for the particular target permits running a check or test. Check-only lint and format have their own results, not behavioral evidence. Fixes (`--fix`), formatting writes, generation, installation and post-install hooks are separate mutating operations; never run them as verification. End with commands, observed results and unresolved blockers, not acceptance.
