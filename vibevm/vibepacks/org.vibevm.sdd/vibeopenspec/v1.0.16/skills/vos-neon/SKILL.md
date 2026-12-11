---
name: vos-neon
description: Coordinate an explicitly requested Neon audit, decomposition or bounded delivery for one OpenSpec change.
---

**Mode 0 — choose the route.** Identify the source mount and change, implementation checkout and revision, proposed mode, and who will coordinate, execute and independently review. Confirm scope and roles before delegation. Ordinary proposal and Neon are alternative starts. From `vos-propose`, offer to import existing work read-only; a question or unresolved fork does not start Neon. Proceed only on explicit selection.

**Find the rule owner before sending work.** Look up the full `flow:org.vibevm.sdd/bounded` identity in the consumer's `vibe.lock`. Require exactly one match. Use its locked version, not a registry checkout, loader directory or guessed latest release. Under `vibevm/vibedeps/org.vibevm.sdd.bounded/<locked-version>` verify the installed manifest's group, name, kind and version against the row. This adapter expects the bounded integration and independent review contract of `org.vibevm.sdd/bounded@1.0.16` (and optional `org.vibevm.sdd/quickplan@1.0.16` when graph coordination is explicitly requested); do not substitute a predecessor or assume an unknown contract is compatible. Resolve each named card under that slot's rules directory and verify all four are readable before any delegation. Use the relevant card for the selected mode; the provider owns Neon procedure.

| Observation | Action | Boundary |
| --- | --- | --- |
| Rule owner absent, ambiguous, incompatible or incomplete | Refuse Neon delegation; name the missing identity, contract or card. | Ordinary work remains available via `vos-propose` and `vos-apply` with portable `tasks.md`. |
| Verified rule owner and selected mode | Open the owner's `decomposing.md` for mode routing; use `neon-audit.md` for audit, `neon-decompose.md` for entry preparation and `lead-bounded.md` for bounded delivery. | Consult the [OpenSpec artifact map](references/openspec-artifacts.md) for the selected branch only. |

For direct agent-mail, resolve `org.vibevm.sdd/vibeopenspec` in the same consumer lock and name the actual installed path to the relevant `SKILL.md` in the message, not a slash command or an unexpanded template. Give each bounded worker only its revision-pinned packet, named role pages and loader-free file paths. Do not send the coordinator's context, private plan, or home paths. No worker discovers local stewardship state. Stop at the selected mode's gate; no automatic transition, installation or checkout change.
