---
name: vibe-do
description: Deliver a new task or resume a pinned change in one repository using Process Neon.
---

Start with `vibe change list`. Resolve explicit titles/slugs or IDs exactly; never ask for flags. No target and multiple open changes: list titles/slugs and stop. One open change plus a free-text task: ask whether to continue/amend it or start a second change. Do not allocate anything until answered.

Use the [entry and execution rules](references/do-modes.md). Verify the consumer's bounded lock, installed package and role cards before delegation. Missing or incompatible? Refuse delegation and offer `/vibe-change` → `/vibe-build` → `/vibe-fold`.

- **Entry Point A:** no open changes and a task, or an explicit new-change choice: audit, freeze the contract at Owner Gate 1, stage pins, decompose and obtain a fresh cold Gate F review before issuing work.
- **Entry Point B:** no arguments and one open pinned change, or a named existing change: check pins and run Gate F; resume delivery without repeating product interrogation. No open change and no task: ask what to deliver.

Pre-check repository boundaries and the fast-lane limits before selecting a gear. End at Owner Gate 2: `/vibe-fold` previews; only the owner's confirmation authorizes fold and close.

Before merge, run `vibe change check --merge-gate` in each affected project (or `python3 scripts/hygiene_check.py --merge-gate .` from the fold skill with the project root substituted for `.`). Stop on open changes or unlanded items. Code reaches integration only with its lossless baseline fold.
