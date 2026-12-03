---
name: vibesdd-change
description: Start a local or bound change with intent, acceptance and pinned operations.
---

Start a local change with `vibe change new --title "Limit retries"`. For a bound change, cite each installed origin document separately. Never pass a bare package coordinate. Use the retained change id in subsequent commands.
Write intent and acceptance before the first operation. Ask only when an unknown changes the contract, never to confirm the stated intent. Use `vibe change op` with `--pin`, one operation at a time. End with `vibe change check ID` and inspect each operation for `fresh`; an exit code alone is not freshness. Report operations and hand off to build, not acceptance.

[Recipe](references/start.md)
