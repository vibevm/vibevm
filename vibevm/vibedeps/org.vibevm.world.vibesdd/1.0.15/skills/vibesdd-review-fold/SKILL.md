---
name: vibesdd-review-fold
description: Replay the merge target and account for every replaced child before folding.
---

Run `vibe change review ID --format markdown` for the PR. Obtain the actual merge-target ref from the PR and run `vibe change review ID --against REF --format markdown`; never assume main. Replay observes the target without checkout or writes; report target_ref and target_oid.
Before refresh use the reconciliation recipe. Stop without refresh on any unresolved stale operation. Only after renewed check, review, integration replay and plan-only show all rows applicable without refusals or dropped children, explicitly apply, then close after every operation is applied. Report the commands, operation outcomes and remaining diagnostics, not a merge verdict.

[Recipe](references/reconcile.md)
