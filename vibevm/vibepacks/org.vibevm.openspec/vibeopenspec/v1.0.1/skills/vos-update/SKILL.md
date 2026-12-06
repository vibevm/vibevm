---
name: vos-update
description: Preview revisions to an existing OpenSpec plan and reopen only decisions those revisions invalidate.
---

Resolve the named change, request and current plan. Compare `vibe change review ID` with `vibe change apply ID --plan-only` against the accepted basis. Identify each affected requirement, task, test and previously frozen choice by name. Distinguish stale evidence from a changed decision. If the basis is stale, show the conflicting target and old/current digests; stop for reconciliation, preserving the pin. Never refresh a pin to make a preview pass.

If the requested outcome is new intent, explain the difference and offer a separate change without creating it. For a refinement, preview each file edit with its reason and effect. Apply only individually approved edits to change artifacts; list accepted, declined and deferred edits. Repeat the read-only review and preview after edits. Show which tasks/tests now need rework, not just which files changed.

| Decision evidence for an affected task | Next action | Stop |
| --- | --- | --- |
| Stale basis | Report the conflicting target and compare the old and current digests. | Stop for reconciliation; keep the original pin. |
| Unaffected frozen choice | Retain its recorded decision. | No reopening or edits on that scope. |
| No prior freeze on the affected choice | Return the task and its invalidated checks to ordinary plan review. | No Neon prerequisite. |
| Recorded Neon freeze on the affected choice | Reopen only that decision and show the change from its frozen terms. | Wait for renewed owner freeze approval on that scope before calling it ready. |

Use the first row even if a provider is installed but never froze this choice. Preserve every unaffected freeze, including other choices in the same task. A missing provider cannot erase a recorded freeze. End with the review still due; no implementation, baseline edits, pin refresh or silent repinning.
