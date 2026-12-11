---
name: vos-ff
description: Draft the missing apply prerequisites in dependency order only when the author requests a batch.
---

Require an explicit batch request, an unambiguous change and a supported schema. Otherwise offer `vos-continue` for one output. Start from the schema's apply prerequisites and follow their dependencies back to inputs. List each concrete path in that closure, expanding proposed capabilities to separate delta files. Mark each present, missing or blocked with its evidence; a tasks file does not prove that the inputs behind it exist.

Draft missing members only, in dependency order and inside the selected change. Read each prerequisite before using it. Preserve present files; report contradictory inputs instead of replacing them. At the first unresolved product fork, name the affected path, the choice and remaining work, then stop without drafting dependent text.

Recompare the expected paths with the actual files, run `vibe process status --change ID --with-gates` and `vibe dialect check`, and report each path with what was written, retained or deferred and why. End at plan review; do not implement, fill in approvals or fold.
