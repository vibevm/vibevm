---
name: vos-bulk-archive
description: Order a selected set of OpenSpec closures and review the remaining changes after each fold.
---

List the selected mount-qualified IDs and their roots; never infer selection from all active changes. For each, follow the `vos-archive` preflight through preview only. Show base/candidate revisions, content hashes and pin bases, portable tasks to retain or resolve, independent evidence, destinations and blockers. Keep each change's evidence separate. Unknown scope or a missing original pin blocks that row.

Compare each planned write with other writes **and reads** (baseline files and requirement targets, delta dependencies and destination paths). List overlapping pairs, the order in which they could be reviewed and why; ask the owner about competing intent. One change may invalidate another even if it stays open. Do not implement code in this workflow.

| Observation | Action | Boundary |
| --- | --- | --- |
| One change approved on current inputs | Use the single finalizer selected by `vos-archive`. | Verify its closure before advancing. |
| First fold succeeded | Invalidate every remaining preview. | Re-plan each open ID with `vibe change apply ID --plan-only` against the new baseline and its original pins. |
| Remaining effects changed | Stop for renewed approval. | Show old versus new target hashes, operations, blockers and retained tasks. Do not reuse batch consent. |

Start another finalizer only on a current, independently reviewed and approved row. For an interruption, inspect that ID using the archive recovery table; do not roll back earlier successes or retry the uncertain command. Report each ID as closed (actual closure path), open (pending or blocked, tasks retained), or stale (new review required, still open). State exactly where processing stopped. There is no atomic batch, even in one repository.
