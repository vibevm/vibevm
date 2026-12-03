---
name: vibe-workflow-driver
description: Request the next evidence-bound workflow prompt.
---

Choose the requested track: [bridge](references/bridge.md), [upgrade](references/upgrade.md), [deslop](references/deslop.md), [import](references/import.md), or [adopt](references/adopt.md). For an Antigravity deslop review see the [independent review packet](references/antigravity-claude-antislop.md).

From the consumer root, check the running binary's workflow verbs and diagnose track support before creating state. Never infer support from package semver. Name an absent verb and request a capable binary; for a missing track return `WF-UNSUPPORTED-TRACK` with the track and required capability. Stop on either refusal.

Delegate to the CLI: `vibe workflow diagnose`, `vibe workflow start` for that track, `vibe workflow status`, then `vibe workflow next`. Return its prompt, pause or refusal. On `awaiting-owner`, surface the decision sheet and use `vibe workflow decide` under the selected control level. Do not simulate transitions or certify the result.
