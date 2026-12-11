---
name: vsk-checklist
description: Check one unresolved question about a selected feature without creating a second task list.
---

Identify the selected node, mount, feature directory and revision. Ask which decision is waiting on evidence. Name the uncertainty as a question, cite the source passage or address that gives rise to it, and agree on a stopping condition: what observation, from whom or from which case, would answer it? If any of these is unclear, ask for that detail rather than fabricating a checklist.

Compare the question and its stopping condition with the existing spec, plan, tasks and evidence for this revision. Use the first applicable row:

| Condition | Return |
| --- | --- |
| Existing evidence or an existing check already answers the same question or calls for the same observation | `skip-redundant` — point to that evidence or check and say whether it is still open. Do not copy its items. |
| A named uncertainty remains without a corresponding check | `propose-check` — return the question, source, observation needed and stopping condition. Keep only items whose answers affect the decision. |

Spec-quality review checks whether written requirements are unambiguous, complete and measurable — separate from runtime behavioral checks (which belong to `vsk-implement` and `vsk-analyze`). For example, “Does the empty-cart requirement in `spec.md` specify a zero item count or an explicit refusal?” cites that requirement passage and stops once the written spec states one unambiguous, measurable outcome; if an existing review note already settles that wording question, point to it.

Reviewer-only `[x]` ticks in pre-existing `checklists/*.md` record specification review only and are never implementation or runtime verification evidence. Return the result to the caller. Do not edit the feature, tick tasks or make an acceptance decision.
