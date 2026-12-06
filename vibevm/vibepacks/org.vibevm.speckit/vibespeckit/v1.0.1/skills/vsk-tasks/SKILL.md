---
name: vsk-tasks
description: Write story-linked vertical tasks and select one whose prerequisites can be shown.
---

Use the selected feature's `spec.md`, its agreed `plan.md`, and project and checkout evidence for the proposed work. With authorization, write caller-visible slices directly in its `tasks.md`, not in a second task ledger. Keep an observable input, response and verification boundary in each slice. Example:

```markdown
## Counter interaction
- [ ] T001 [US1] Submit an empty scan from the form; show Scan a slip and observe zero directory calls.
- [ ] T002 [P] [US1] Scan the approved sample through the form; show its assigned shelf.
```

Read the file and check that both `[US1]` labels resolve to `spec://org.example/counter/desk/pickup/spec#US1` in the selected feature. The reader reports work items `work-t001` and `work-t002`; these are not requirement units. Record topology and readiness separately:

| Candidate | Predecessors | Prerequisite evidence at selection | Decision |
| --- | ---: | --- | --- |
| T002 | 0 | No approved scanner sample available to the bound runner | Topology only; hold the shelf case |
| T001 | 0 | Empty-input decision agreed; form and recording directory available to the bound runner | Offer the empty-scan slice instead |

Ask for the actual evidence; if the runner or the form is missing, T001 also waits. Passing a behavior check and independent acceptance are later observations. `[P]` is a label, never a concurrent-write permit; check authorized write paths and conflicts separately. Neither an empty predecessor list, file order, a checked box nor `tasks.md` being present decides readiness.

Keep constraints single-sourced: cite `data-model.md` and `Entity.field` **after** the canonical `- [ ] TNNN [P] [USN]` header (`PROP-083`) rather than copying constraint prose into task lines; restate a constraint inline only when introducing a stricter narrowing for that slice.
