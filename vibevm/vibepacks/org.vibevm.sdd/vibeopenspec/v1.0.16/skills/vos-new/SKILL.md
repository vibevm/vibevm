---
name: vos-new
description: Scaffold one explicitly named OpenSpec change and identify its first drafting target.
---

Require a change ID and a short intent. Resolve the project's OpenSpec mount and its owner, the supported schema and the planning destination. Check the project binding if present: does it identify this source and implementation root? A conflicting binding, ambiguous owner, unsafe path, or unsupported schema is a stop, not permission to pick another root. Check active IDs and the exact destination (including links); if occupied, show the collision and offer `vos-continue`, without overwriting or resuming automatically.

Show the creator, `changes/<id>/` under the selected source, and the schema metadata it will create. On an explicit creation request, use only that schema's create-only scaffold. For the ordinary `spec-driven` layout, create the vacant change directory and `.openspec.yaml` with the selected schema and creation date. Recheck the destination at creation. If a configured lifecycle requires an unavailable creator, report that requirement; do not invent its outputs. An external OpenSpec creator is optional and must be explicitly selected and available. Never substitute native `vibe change new`.

Report the paths actually created, schema, and first ready artifact (normally `proposal.md`) from the selected process. Stop before drafting it. If creation only partly succeeded, list the residual paths; do not retry over them.
