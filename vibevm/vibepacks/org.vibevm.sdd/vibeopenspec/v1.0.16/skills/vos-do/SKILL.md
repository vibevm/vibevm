---
name: vos-do
description: Coordinate bounded delivery for one OpenSpec change.
---

Identify the source mount, implementation checkout, revision and roles. For a change touching at most two files with no API, wire, schema or unresolved fork, offer the fast lane (`vos-propose` → `vos-apply`). For 3+ tightly coupled domains or high-uncertainty technical assumptions needing pre-production spikes and a dual-plan vertical slice, suggest `vos-do-big`. For a contract spanning repositories, suggest `vos-do-group`; do not dispatch without consent.
Verify `flow:org.vibevm.sdd/bounded` against a unique consumer lock row and its installed manifest (kind, group, name, version); require `org.vibevm.sdd/bounded@1.0.16` and readable role pages. If unavailable, offer `vos-propose` and `vos-apply`. For explicitly requested graph work, verify optional `org.vibevm.sdd/quickplan@1.0.16` the same way; otherwise use portable tasks.
Use the [OpenSpec artifact map](references/openspec-artifacts.md). In Overlay Stealth keep audit, contract, packets and other scratch under the out-of-tree Vibe project or campaign directory, never in the upstream checkout.

**Entry Point A — new idea.** Run Mode 1 with `neon-audit.md`; present verified facts, open choices and exclusions. Stop on kill or unresolved forks. At Owner Gate 1 freeze `CONTRACT.md` only after explicit approval.
Mode 2: write vanilla OpenSpec 2.2 `proposal.md`, capability deltas, `design.md` and `tasks.md` in `openspec/changes/<id>/`. Use English `SHALL`/`MUST` modals and `#### Scenario:` headers. Run `vibe dialect check`, then immediately `vibe change pin <mount>:<id>`. Stop on any failure.
**Entry Point B — existing pinned change.** Use the named change or auto-select only a single open change from `vibe change list`; ask if ambiguous. Skip Mode 1. Run `vibe dialect check`, verify the original `vibe-change.toml` pins against the basis and stop on missing or stale pins; do not silently repin.

Both entries pass Gate F (`neon-decompose.md`): independently check slice boundaries, dependencies and demonstrable acceptance before Mode 3. Use `lead-bounded.md` for delivery; each worker gets `worker.md` and one revision-pinned packet only, never private steward discovery.
Independently verify a caller-visible behavioral witness against the candidate revision. When `specmap.toml` exists, also run `vibe specmap --check --with-change <mount>:<id>`. A trace or worker report alone cannot complete a task.
Owner Gate 2: present `vos-verify` and the witness. Only after approval run `vos-archive`: `vibe change fold <mount>:<id>` integrates and archives in one step. Never follow it with `vibe change close`.
