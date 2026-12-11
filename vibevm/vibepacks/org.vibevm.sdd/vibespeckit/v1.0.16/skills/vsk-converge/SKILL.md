---
name: vsk-converge
description: Compare witnessed feature gaps with existing work and append only the task lines the owner approves.
---

Use the selected feature's evidence record (`<vibespeckit-slot>/references/feature-evidence-contract.md`), spec and `tasks.md`. Confirm the revision, mount, feature directory and served story. For each witnessed mismatch, keep its evidence pointer and key it by `(full unit address, input/conditions, expected behavior, observed behavior)`. Use the complete feature path and fragment, not just `US1` or `FR-001`. A missing runner, a missing trace edge and an unrun test aren't observed behavior. Send those back as verification needs.

Read the current feature's lowered work items and their original task lines. Compare each key with those lines and the other rows in this preview:

- `duplicate`: the same mismatch already has a task or a proposal here. Cite the task or proposal; do not append it again.
- `covered`: different wording or a different observed symptom, but an existing task explicitly requires the same behavior on this input. Cite its ID and explain the overlap; a shared story tag or check mark alone is insufficient. If coverage is unclear, ask.
- `new`: neither comparison accounts for the mismatch. Show the unit, witness, linked story and exact proposed line with a free task ID. For example:

```markdown
- [ ] T003 [US1] Correct the displayed count: spec://org.demo/shop/speckit/001-cart/spec#FR-001 | input: two items | expected: 2 | observed: 1
```

Preview without writing anything. Ask for approval by key and exact proposed line; silence, reject-all or approval of a different line changes zero bytes. Approval applies once to this preview, not to all future gaps. Immediately before appending, re-read `tasks.md`, check the revision, story, evidence, unused ID and duplicate/coverage results. If the preview is stale, stop and preview again. Append only approved `new` lines, retaining every original byte, using the file's line ending and adding a separator only when needed. Never renumber or tick existing tasks. Ensure each addition lowers to one unchecked work item serving the intended story in the same feature; leave siblings untouched.

Report appended IDs and the rejected, duplicate and covered keys separately. On a fresh pass the recorded key is a duplicate even if its checkbox changed. New observations require a new decision. Do not edit the implementation, create a task database, fold, pin or archive the feature.

Report live behavior that matches no declared requirement unit in an orthogonal `unrequested` lane — separate from `duplicate`, `covered` and `new` — for explicit owner choice: specify via `vsk-specify`, justify in place, or schedule removal. Never silently delete `unrequested` behavior and never force it into a unit-keyed task tuple.
