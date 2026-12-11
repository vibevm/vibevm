---
name: vos-archive
description: Review one OpenSpec change against its original checkpoint and choose one spec finalizer.
---

Resolve the node, source directory, mount-qualified ID, active path and exact archive destination. Work at that node. This action folds specs or records a prior integration; a request to implement code belongs to `vos-apply` and does not authorize either finalizer.

1. Reconcile the portable `tasks.md` against the actual work. Name outstanding tasks and their disposition. Require independent behavior evidence for the candidate (runner, assertions exercised, result), not checked boxes or trace links alone. Stop if required work or evidence is missing.
2. Inspect the original `vibe-change.toml` and its operation bases. A missing checkpoint is a stop: describe the current basis and ask for an intentional, separate `vibe change pin ID` checkpoint before a new review. A new pin cannot prove a historical base. Never refresh pins to bypass drift.
3. Before archive, including after a rebase, run `vibe dialect check` and `vibe change fold ID --plan-only`. Show the operation and diagnostic rows by capability. In particular, removal against a missing capability baseline may be already-applied here although upstream strict change validation can pass and upstream archive still refuses. Absence alone is not evidence that the implementation retired the behavior.
4. Present the base and candidate revisions, original pins, content hashes of source inputs (including task evidence and pins), each delta and affected baseline target; record absence explicitly. Show the planned result and the exact prospective closure location. Require an active change and a vacant destination. Ask for approval of **one** named action against these inputs. Immediately before it, compare revisions, hashes, active path and archive destination again; any drift reopens review.
5. **Pre-archive intent reconciliation:** If implementation uncovered behavioral constraints that alter the promised intent, stop archive and route through `vos-update` and fresh re-review before archiving; never mutate the baseline directly.

| Reviewed state | Action | Boundary |
| --- | --- | --- |
| Pending operations, no blockers | `vibe change fold ID` | Folds pending specs and archives on success. Never follow with close. |
| Prior integration independently verified | `vibe change close ID` | Only if all effects already match. Archive without rewriting the baseline. |
| Conflict or changed review inputs | Stop. | Preserve original pins and reopen review. |

After a finalizer, inspect the baseline results, active path and matching archived `closure.toml` (ID, delta identity and operation results). Report the actual path and observed effects. An interruption or missing success message does not authorize a retry. Classify from disk before proposing anything:

| Interruption evidence | Action | Boundary |
| --- | --- | --- |
| Active absent, matching archive and reviewed results | Report already closed. | No further command. |
| Active intact, destination vacant, hashes and plan explain the state | Offer explicit recovery review. | Name the remaining action and evidence; obtain fresh authorization before any write. |
| Mixed paths, missing receipt or unexplained bytes | Stop as ambiguous. | Preserve both paths and evidence; no retry or repair. |
