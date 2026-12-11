---
name: vsk-do
description: Coordinate bounded delivery for one Spec Kit feature.
---

Identify the node, source mount, feature, implementation checkout and revision. Verify `flow:org.vibevm.sdd/bounded@1.0.16` against a unique consumer lock row, the installed manifest (kind, group, name, version) and readable role pages. If unavailable, offer ordinary `vsk-specify`, `vsk-plan`, `vsk-tasks` and `vsk-implement` instead.
Use the [Spec Kit artifact & parallel map](references/speckit-artifacts.md). Only for an explicitly requested read-only frontier assessment, verify optional `flow:org.vibevm.sdd/quickplan@1.0.16` the same way and consult `steward-parallel`. A proposal is not permission to dispatch.
In Overlay Stealth keep audit, contract, packets and scratch under the out-of-tree Vibe project or campaign directory, never the upstream checkout. For 3+ coupled domains or high-uncertainty technical assumptions needing spikes and a dual-plan vertical slice, propose `vsk-do-big` before sending work. For a cross-repository contract propose `vsk-do-group` before sending work.

**Entry Point A — new feature.** Mode 1 (`neon-audit.md`) tests the idea against evidence and counter-evidence. A `kill` writes zero files or directories under `specs/`. Bring unresolved forks to the owner; freeze `CONTRACT.md` only on explicit approval at Owner Gate 1.
Mode 2: author vanilla Spec Kit 1.4 `specs/<feature>/{spec,plan,tasks}.md`. Run `vibe dialect check --json` and `vibe units --space change` scoped to the feature. Resolve missing artifacts or mismatched units before decomposition.
**Entry Point B — existing feature.** Use the named `<mount>:<feature>`; auto-select only when `vibe change list` returns one unambiguous feature. Never trust .specify/feature.json to choose between features. Skip Mode 1; run `vibe dialect check --json` on the selected source and verify its artifacts before Gate F.

Both routes: at Gate F use `neon-decompose.md` for independently reviewed slices and checks. Mode 3 uses `lead-bounded.md`; each worker receives `worker.md` and its revision-pinned packet only. No private steward discovery or sibling-task reads.
Reconcile each completed task against a behavioral witness from a validated `verify-capability.toml` provider. When `specmap.toml` exists also run `vibe specmap --check --with-change <mount>:<feature>`. Neither trace links nor marked tasks prove behavior.
Owner Gate 2: present `vsk-analyze` findings and witnesses for approval in place. Use `vsk-sync` only with separate authorization; retain the feature and its task history.
