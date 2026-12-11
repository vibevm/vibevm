---
name: vibesdd-review-fold
description: Review a native change against its actual target and recover an interrupted apply or close without repeating the baseline write.
---

Use the [review recipe](references/reconcile.md#review) to record the retained ID, exact source revision, target ref and resolved OID, acceptance, touched addresses, diff and witness identities together. Report behavioral objections separately from standards and style, including phantom completions found manually or via [hygiene check](scripts/hygiene_check.py) (`--task-refs`, `--anchors`). Run a conditional ripple check only when touching a public signature, default, schema/wire format, lock or permission boundary; skip it without boilerplate otherwise. Review and replay are observations, not approval to apply or close.

On un-reconciled intent drift before fold, detect and stop: route back to `vibesdd-change` (`Update`) and re-run a fresh review per `PROTOCOL.xml` `ZERO-BYPASS` (never mutate baseline directly).

For stale pins or a refused row, [reconcile the whole proposal](references/reconcile.md#reconcile) before requesting fresh authority. For a lost response, skip the normal write sequence: [inspect the same ID](references/reconcile.md#recover-after-response-loss) first. Report reviewed, applied and closed separately; say unknown wherever the evidence does not establish a state.
