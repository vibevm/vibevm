---
name: vibe-workflow-driver
description: Request the next evidence-bound workflow prompt.
---

For import or adoption, run `vibe workflow diagnose` first. After the owner selects a disposition, follow the [import](references/import.md) or [adopt](references/adopt.md) card for that request instead of the shortcut below.

The shortcut supports [bridge](references/bridge.md), [upgrade](references/upgrade.md) and [deslop](references/deslop.md). For an Antigravity deslop review see the [independent review packet](references/antigravity-claude-antislop.md).

From the consumer root, run `bash vibevm/vibedeps/org.vibevm.world.vibesdd/1.0.16/bootstrap/workflow-driver.sh bridge bridge-first`, substituting bridge, upgrade or deslop and a stable nonempty creation key. Return the committed prompt, decision sheet or refusal. On `awaiting-owner`, stop for the owner; never ACK a pause or loop on `next`.

Without Bash, invoke the CLI directly in the same directory:

1. Run `vibe workflow start --help`, `vibe workflow status --help`, `vibe workflow next --help`, `vibe workflow decide --help`, and `vibe workflow diagnose --help` separately. On the first failure report `Unsupported workflow verb: VERB; use a capable binary.` Stop before start. Package semver is not evidence of support.
2. Run `vibe workflow diagnose`. If it succeeds, run `vibe --json workflow start --track bridge --creation-key bridge-first` once, substituting the same track and key. Start itself checks the track before allocation. On refusal return the diagnostic unchanged; for `WF-UNSUPPORTED-TRACK` name the requested track and the required `workflow start --track TRACK` capability. Stop on error.
3. Read the nonempty `session_id` string from that JSON object. Substitute its value for ID in `vibe workflow status --session ID` and `vibe workflow next --session ID`. Return the output; submit neither evidence nor an owner decision on the operator's behalf.
