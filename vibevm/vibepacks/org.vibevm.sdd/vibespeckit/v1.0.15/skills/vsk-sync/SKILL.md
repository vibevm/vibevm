---
name: vsk-sync
description: Refresh the selected node’s generated dialect mirrors on explicit request.
---

Use this card only when the owner asks to write mirrors. For a question about a feature or a verification request, keep reading the authoritative Markdown; no refresh is required.

Resolve ROOT to the exact workspace node the owner selected. Check its coordinate and declared dialect source rows, and show the mount names before writing: this operation covers **all** dialect mounts on that node, not just the current feature. If the selection is ambiguous, ask which node; do not substitute the workspace root. Pass the resolved path as one argument:

```text
vibe dialect sync --path ROOT --json
```

Report each `mount`, `status`, `written` and `removed` from the result. A stale generated file may be replaced or removed; an unchanged run reports zero writes and removals. A missing mount may be generated. An existing mount without its regular LOWERED.toml marker, even an empty directory, is not ours: report the refusal and stop. Do not mark, delete or adopt it, or fall back to install or reinstall.

The source Markdown remains authoritative. Leave other nodes, dependencies, boot and skill projections alone. Sync does not accept a feature, update a baseline, or pin, fold or archive work.
