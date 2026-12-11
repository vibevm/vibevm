---
name: vibe-fold
description: Review a native change against its actual target and recover an interrupted apply or close without repeating the baseline write.
---

## Phase 1 — preview (read-only)

Use `vibe change list`; resolve a named title/slug, otherwise select the sole open change. With multiple candidates list human titles/slugs and ask; with none stop. Run `vibe change review ID --against REF --with-coverage` and `vibe change fold ID --plan-only`.

Use the [review recipe](references/reconcile.md#review) to record the retained ID, exact source revision, target ref and resolved OID, acceptance, touched addresses, diff and witness identities together. Report behavioral objections separately from standards and style, including phantom completions found manually or via [hygiene check](scripts/hygiene_check.py) (`--task-refs`, `--anchors`). Run a conditional ripple check only when touching a public signature, default, schema/wire format, lock or permission boundary; skip it without boilerplate otherwise. Review and replay are observations, not approval to apply or close.

On un-reconciled intent drift before fold, detect and stop: route back to `vibe-change` (`Update`) and re-run a fresh review per `PROTOCOL.xml` `ZERO-BYPASS` (never mutate baseline directly).

For stale pins or a refused row, [reconcile the whole proposal](references/reconcile.md#reconcile) before requesting fresh authority. Summarize what will change, observed tests, coverage gaps and objections. Ask whether to fold this exact diff and close the change. Stop for the answer.

## Phase 2 — after explicit human approval only

If the reviewed inputs still match, run `vibe change fold ID` once. Verify the baseline; if `specmap.toml` exists refresh with `vibe specmap`, then run `vibe change close ID`. Stop on failure. Commit if authorized. In any bound quickplan leaf, record the actual commit in `evidence = ["<commit-sha>"]`, set `state = "accepted"`, and refresh `steward-goal` and `steward-tree`. If commit evidence is missing, leave the leaf pending.

For a lost response, skip the normal write sequence: [inspect the same ID](references/reconcile.md#recover-after-response-loss) first. Report reviewed, applied and closed separately; say unknown wherever the evidence does not establish a state.
