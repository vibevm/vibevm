---
name: vsk
description: Identify the feature and explain its available authoring routes without selecting one.
---

Start in the selected node. Read its coordinate and declared Spec Kit source row; `vibe change list` lists candidates. Ask for the mount and feature if the request fits more than one. Neither the branch nor .specify/feature.json settles the choice. Never update that pointer or launch another skill from this card.

For example, “work on pickup” could mean `desk:pickup` or `desk:pickup-notes`. Return both and stop before suggesting a write. Given the exact `desk:pickup`, inspect `vibe process status --change desk:pickup --with-gates --json`. A useful answer when only the spec exists is: node `org.example/counter`, mount `desk`, feature `pickup`, edition `speckit/1.4`, effective process `core`; spec done, plan ready, tasks waiting. Report the actual process, artifact states and gates rather than assuming these defaults. Both responses are read-only; a qualified subject is not authorization.

Offer the appropriate next entry by name:

- Classic: stay with the project's upstream integration; use `speckit-classic-setup` for setup discovery.
- Linear: `vsk-specify` → `vsk-plan` → `vsk-tasks`; use `vsk-clarify` for a decision that blocks the spec, or `vsk-constitution` for project-wide principles. No Neon binding is needed.
For an explicit read-only live product audit use `vsk-fix` before delivery.

- Bounded delivery: choose `vsk-do` for one feature, `vsk-do-big` for a high-uncertainty multi-domain program, or `vsk-do-group` for a cross-repository contract, only on explicit opt-in. If the bounded provider is missing, stay with the linear route.
- Campaign request: route worktree and slice tracking to the installed `steward-campaign`.

Transition names are discovery only: `speckit-to-vibespeckit`, `vibespeckit-to-speckit`, `speckit-to-vibesdd`. Do not attach, detach, import, fold, pin or archive a feature as part of routing.
