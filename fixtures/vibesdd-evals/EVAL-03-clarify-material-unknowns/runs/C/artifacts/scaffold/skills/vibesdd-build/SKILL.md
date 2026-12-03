---
name: vibesdd-build
description: Resume retained work and report observed test evidence.
---

## Resume
Read intent, acceptance, retained work and current diff. Run `vibe change check ID` and `vibe process status --change ID --with-gates`. Reconcile actual code, tests and outstanding tasks, name the next unfinished task and resume it even when every artifact exists. Neither file presence nor a satisfied gate proves implementation.
Make scoped code and test edits, including outside artifact paths. Never edit baseline units directly. Add a verifies edge on the test naming the exact requirement. Use `vibe coverage --change ID` to find missing edges or runs. Execute the identified tests and record observed output with the adapter below. End with commands and observed results, not acceptance.

[Recipe](references/evidence.md)
