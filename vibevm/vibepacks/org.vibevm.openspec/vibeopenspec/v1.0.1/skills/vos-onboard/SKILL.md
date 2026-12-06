---
name: vos-onboard
description: Walk through one small change with the owner, from a read-only baseline to an independently witnessed result.
---

Offer a disposable scratch project or one small real change the owner selects. Agree on the node (`ROOT`), authored OpenSpec directory, change and implementation checkout. Ask before creating even a scratch directory. Identify the manifest's dialect row, actual generated mount, open directory, original pin if present, archive destination and any existing receipts. Show the before state with file paths and hashes; record absent items as absent.

| Observation | Action | Boundary |
| --- | --- | --- |
| Node selected, read-only start | `vibe dialect check --path ROOT` | Show diagnostics; no setup or sync. |
| No skill loader | Read the package's installed `skills/vos/SKILL.md` directly. | Follow the named cards from the installed package without projecting skills. |
| Missing CLI, card or runner | Stop. | Give the exact node, change, unmet prerequisite and next command or witness to resume. |

Read `vos` to pick one action. With no change yet, offer the scaffold and show its destination before asking to create it. For an open change, read its proposal, delta, baseline and `tasks.md`; preview the spec fold with `vibe change apply ID --plan-only`. Before each write (artifact, checkpoint, code or task update, mirror refresh, archive), name the target and effect, ask, and wait. Declining a step ends the walk at the last observed state.

Use the project-required check and its explicitly bound local runner; show the exact arguments, working directory, scenario and expected observation before running it. Obtain consent for any runner side effects. Show exit status, actual tests run and independent evidence, or name the missing witness rather than marking the task done. Implementation (`vos-apply`) and spec finalization (`vos-archive`) need separate decisions. Recompare the before/after baseline hashes and receipts after an approved step: distinguish changed authored specs, derived mirror, active pins and archived closure from files that remained untouched. Finish with one next witness the owner can reproduce.

Compatible detach leaves authored files and historical sidecars in place but ends Vibe enforcement; pristine export creates a separate copy at a new destination. Neither is part of this tutorial. Do not detach, export or remove receipts to illustrate the difference.
