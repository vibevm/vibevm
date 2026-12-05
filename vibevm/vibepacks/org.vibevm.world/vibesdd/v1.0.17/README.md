# VibeSDD

Version `1.0.17` keeps six ordinary workflows. Its seventh declared entry, [openspec-to-vibesdd](skills/openspec-to-vibesdd/SKILL.md), is an explicitly invoked transition from vanilla or attached OpenSpec. Read the pinned provider's card outside the target for a loader-free preview; installing, projecting or using the ordinary driver does not run it.

For a status request, run `vibe workflow diagnose` from the consumer root. This is read-only and needs no session. Use the [vibesdd-inspect recipe](skills/vibesdd-inspect/references/report.md) for a change-level report. Stop here for inspection.

For a workflow request, follow the [workflow driver without a skill loader](bootstrap/workflow-driver.md) to start a track and read its first prompt. Cursor, Antigravity and Claude Desktop can use the same commands directly. No MCP registration is required.

Use `vibe skill install` only for supported project loaders. Check the per-skill results and report skipped projections, drift and unresolved references; a zero exit code alone does not establish that the driver was installed.
