# OpenSpec artifacts and bounded delivery

Paths below are relative to the selected change unless the coordinator names a separate audit or entry directory. Do not copy the provider's rule pages into the change.

## Mode 1: what can we freeze?

| Observation | Action | Boundary |
| --- | --- | --- |
| Owner selected import of an existing proposal | Read `proposal.md`, capability deltas in `specs/`, `design.md` and `tasks.md` as evidence. Cite earlier owner choices with their locations. | Preserve every imported byte. Do not restart authoring or treat a draft as a decision. |
| Analyst accounts disagree | Record the discrepancy and source locations in `ANALYST-QUESTIONS.md` in the audit area. Return to the named sources at the baseline revision. | Distinguish the verified observation from a recommendation; unavailable evidence stays unknown. |
| Consequential decision unresolved | Present the fork to the owner on the decision sheet, with options, recommendation and consequences. | Wait for an explicit selection; do not freeze or decompose. |

Have an independent auditor check a different axis from the scouts (for example the end-to-end caller where they examined individual capabilities). Trace disputed and high-impact claims back to original evidence. Scan the **entire** proposal, deltas, design, tasks and decision record for contradictions, implicit choices and exclusions before requesting confirmation of the resulting product boundary. A quiet owner, an audit report or a contract file on disk does not clear the freeze. Only after the separate freeze gate, refresh the bound project context or ADR if separately authorized; do not change product artifacts during import.

## Mode 2: what will demonstrate the frozen behavior?

Keep the vanilla OpenSpec 2.2 layout under `openspec/changes/<id>/`. Write normative requirements with English `SHALL` or `MUST` and `#### Scenario:` headers. After `vibe dialect check` passes, immediately checkpoint the reviewed basis with `vibe change pin <mount>:<id>`.

Map the confirmed scope and exclusions to `proposal.md`, the promised scenarios to each capability's `specs/<capability>/spec.md`, and implementation decisions to `design.md`. Give each demonstrable slice a stable entry ID, explicit reads/writes, prerequisites and exact acceptance check. List those outcomes and checks in `tasks.md`. A new product choice goes back to the owner, not into an entry by assumption.

The independent Entry Skeptic reads **across entries**: trace the effect on callers, conflicting accesses to shared files, semantic regressions even across disjoint files, and dependency order and versions. Try a negative control and check that the named filter actually runs the intended test. Return a faulty prerequisite to its source, then review the affected entries again. Neither F0 design review nor implementer self-review clears an entry.

## Mode 3: who may accept one slice?

Only the coordinator preflights `main` and the integration checkout, pins base and candidate revisions, and checks those identities again before integration. Stop on drift. A worker does not switch, refresh or publish that checkout. Send one reviewed entry with its revision, implementation perimeter, exact checks, observable expected result and actual loader-free skill path. Accept independently against the pinned pair: inspect the diff, the caller-visible witness, the command and nonzero test count. A worker report alone leaves the task unchecked.

## Which task list travels with the change?

Default to the self-contained `tasks.md`. Do not discover private plans. Only a coordinator with explicit graph authorization and an exact project/worktree/change/context binding may use bound entries as authority. On mismatch stop graph work; do not guess a replacement. Project entries into `tasks.md` in entry order with their IDs, outcomes and acceptance checks. Refresh after each acceptance unless the owner explicitly requested milestone batching.

| Observation | Portable marker or next action | Boundary |
| --- | --- | --- |
| Accepted | `[x]` | Only independent acceptance completes the task. |
| Open or blocked | `[ ]` | Keep its ID and any blocking question visible. |
| Deferred | `[ ]` | Label it deferred and retain the reason. |
| Dropped | `[ ]` | Label it dropped and retain the reason. |
| Stale projection at a boundary | Stop verify, archive and detach; report the entry IDs and differences. | Reconcile at each milestone and before verify, archive or detach under separate write authority. |

Batching permits lag **within** the named milestone only. Compare the entire ordered projection with accepted entries and their dispositions, including missing or extra IDs and stale checkboxes. Read-only verification reports a mismatch; it never runs a mutating renderer, writes `tasks.md` or repairs private state. Resume the requested operation only after reconciliation.
