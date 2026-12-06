---
name: vsk-constitution
description: Preview how a charter amendment changes principle text, addresses and their consumers.
---

The charter belongs to the node, not to the current feature. Read `.specify/memory/constitution.md` and list its baseline principles with `vibe units --space baseline --kind principle`. Match the node, mount, source file and inclusive lines. Search authored references for each affected full address, including neighboring features; name any references outside the inspected scope as unchecked.

Example charter:

```markdown
# Counter charter
## Core Principles
### I. Keep slips private
Never display a full slip code.
```

In `org.example/counter` on mount `desk`, lines 3–4 lower to `spec://org.example/counter/desk/constitution#Keep_slips_private`. Present this preview **before editing**:

- Renumber `I.` to `II.` with the same title and body: old and new address both `spec://org.example/counter/desk/constitution#Keep_slips_private`. References do not move.
- Replace the title with `Hide slip codes` and replace “Never display a full slip code.” with “Display only the final two characters.” New address: `spec://org.example/counter/desk/constitution#Hide_slip_codes`. The reference on FR-001 in the pickup spec still points to the old address. List that source and the proposed retarget; do not silently fix it.

Ask for approval of the text and the exact affected files separately. Without it, leave the original bytes intact. On approval, edit only the authorized source, rerun the baseline query and inspect links against the preview. Report unresolved references; a renamed principle or bumped version does not prove a feature behaves correctly.

**Intent-firewall:** when a prompt mixes charter amendments with implementation, refactoring or operational requests, partition the request — amend only `.specify/memory/constitution.md` here and defer all non-charter work to a `Next Actions` list without editing code or feature files.

State semantic versioning clearly when bumping the charter: `MAJOR` for backward-incompatible removals or redefinitions of existing principles, `MINOR` for new principles or materially expanded obligations, and `PATCH` for non-normative clarifications or typo fixes. Never leave ephemeral HTML-comment scratchpads (`<!-- ... -->`) inside `constitution.md`.
