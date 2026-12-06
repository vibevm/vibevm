---
name: vos-continue
description: Find and advance one concrete missing output of the selected OpenSpec change.
---

Read the named change's proposal, schema dependencies and existing outputs. Run `vibe process status --change ID --with-gates` and `vibe dialect check`. Expand the capabilities named by the proposal into individual `specs/<capability>/spec.md` paths and compare that list to the files on disk. A process can report `done` on the first glob match. Report gates separately: an unchecked approval is not a missing file.

| Observation | Next action | Stop |
| --- | --- | --- |
| Invalid delta or unclear capability scope | Show the diagnostic and path or ask which capability is intended. | No successor output. |
| Partial capability set | Repair one missing named delta after reading its baseline and proposal. | Show the exact path and remaining members; do not advance to design or tasks. |
| Complete set, approval required | Identify the outstanding decision and who can approve it. | Do not create a file to stand in for approval. |
| Complete set, next artifact ready | Draft one ready artifact from its actual dependencies. | Report the path and next frontier; no implementation. |
| No missing outputs | Summarize the artifacts and outstanding review. | No writes. |

Apply the same one-output limit before any deltas exist: draft only the first ready member. Never infer that a checked task is tested or that a present artifact has been approved.
