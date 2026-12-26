---
name: vibe-do-group
description: Coordinate one contract and closure decision across two or more repositories.
---

The usual start is direct pairing: the owner tells two or more agents to do a job together. Accept such a request or a new cross-repo task (Entry Point A) or resume the named `GROUP-STATE.toml` in one turn (Entry Point B). Identify the hub, members, branches and contract boundaries, and bind a topology: a preset, or the owner's own network, checked against its invariants. N >= 2; three or more parties are native participants, not independent pairwise waves.

Before contacting members, follow the [group binding and routing rules](references/group-binding.md). Verify the locked bounded protocol, templates and routing driver. If no `routing=<driver-id>` is supplied, propose an available route and wait for owner confirmation.

Collect product decisions at one owner gate. Bind each native change to the frozen contract in Mode 2. Bring the joint witness and every member's preview to the Unified Owner Closure Gate; never fold or close on a worker receipt alone.

Before merge, run `vibe change check --merge-gate` in each affected project (or `python3 scripts/hygiene_check.py --merge-gate .` from the fold skill with the project root substituted for `.`). Stop on open changes or unlanded items. Code reaches integration only with its lossless baseline fold.
