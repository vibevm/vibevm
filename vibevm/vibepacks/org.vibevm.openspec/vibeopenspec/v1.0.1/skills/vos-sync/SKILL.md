---
name: vos-sync
description: Refresh a node's derived mirrors, or preview a change against authored specs without closing it.
---

Ask which object should change, and where: **generated mirrors under the selected node**, or **authored capability specs with the change left open**? If the user wants code implemented, use `vos-apply` instead. A spec fold is not code implementation.

For mirrors, resolve `ROOT` to the exact node, not merely its enclosing workspace. Read every dialect source row there. Show a row per dialect/edition with its source directory, resolved `vibevm/vibespecs/<mount>` destination, and ownership (`LOWERED.toml` for an existing mount). Compare expected lowered files with disk and list potential creations, replacements and stale entries to remove, including marker changes. Include unchanged rows. If the inventory is uncertain or an existing directory is unmarked, even if empty, stop without writing. Show siblings as out of scope. The command has no mount selector.

| Observation | Action | Boundary |
| --- | --- | --- |
| Only part of the node approved | Stop. | No sync. Present the uncovered mounts; do not broaden consent. |
| Entire listed node approved | `vibe dialect sync --path ROOT` | Recheck the inventory first. Report status, written and removed for each mount, not just totals. |
| Keep the change open | `vibe dialect check --path ROOT` then `vibe change apply ID --plan-only --path ROOT` | Preview only. No mirror or authored writes. |

For the preview use the mount-qualified open change ID. If dialect checking finds errors, show them and stop. For each capability list the target requirement, ready operations, already-applied operations and conflicts with their reasons. Report what would reach the authored baseline and confirm the change is still active. If the request was to *write* those edits while keeping it open, explain that this route supplies a plan only. Do not reinstall, finalize, or move an archive back to the active tree.
