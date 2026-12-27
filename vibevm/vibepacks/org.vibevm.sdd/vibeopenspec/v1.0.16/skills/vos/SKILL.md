---
name: vos
description: Answer questions about an OpenSpec change or route an explicit request to its installed skill.
---

Identify the planning root and OpenSpec source mount, the implementation root (if different), and the change by its mount-qualified ID. For creation use the requested new ID. Say which paths the request would read or write. If two stores or changes fit, name them and ask which; if the schema is unsupported, give its name and stop. A question about a write does not request the write.

| Request | Next action | Stop |
| --- | --- | --- |
| Status or hypothetical | Answer from the current files, `vibe process status --change ID --with-gates` and, for delta questions, `vibe dialect check`. | Report the next eligible action and its scope; no writes or session allocation. |
| Investigate behavior | Read `vos-explore`. | Return findings; capture needs consent. |
| Start a named change | Read `vos-new`. | Scaffold only. |
| Advance one artifact | Read `vos-continue`. | Stop after one concrete output or blocker. |
| Draft a reviewable plan | Read `vos-propose`. | End at plan review. |
| Explicit batch of missing artifacts | Read `vos-ff`. | End at the apply prerequisites or first unresolved choice. |
| Revise the existing plan | Read `vos-update`. | End at review of the affected scope. |

For an explicit implementation, verification, sync, archive, bulk archive or onboarding request, select the corresponding installed `vos-*` card and state its scope before following it. Never route into migration. Without a slash-command loader, resolve `org.vibevm.sdd/vibeopenspec` in the project's lock and read `skills/<name>/SKILL.md` under that installed owner. If the card is missing, name the missing route and stop rather than impersonating it. Ordinary authoring needs neither a classic CLI nor an optional planning or rules provider; don't start Neon or open a private plan to answer a question.

For an explicit read-only live product audit use `vos-fix` before delivery.

Choose the delivery gear with the owner: ordinary `vos-propose` → `vos-apply` → `vos-archive`; bounded single-change `vos-do`; high-uncertainty multi-domain `vos-do-big`; cross-repository `vos-do-group`. For campaign worktrees, slice tracking or closure, route to `steward-campaign` if installed. None of these is implied by a status request.
