---
name: vos-do-group
description: Coordinate a cross-repository wave for the local OpenSpec change.
---

Match `flow:org.vibevm.sdd/bounded@1.0.16` to exactly one consumer lock row and verify the installed slot identity, version and digest. Open `flow:org.vibevm.sdd/bounded#rules/do-group.md` from that slot. Stop if unavailable.
Resolve `routing=<driver-id>` under `flow:org.vibevm.sdd/bounded#rules/routing/DRIVER-CONTRACT.md`. If omitted, propose a driver and roster; confirm both with the owner before contacting peers. An ambiguous route is a stop.

**Entry Point A — new wave.** The hub records repositories, roles, revisions and resource locks in `GROUP-STATE.toml`. Run baseline checks and the bilateral audit; present one consolidated decision sheet. Require owner approval and unanimous `T0-FROZEN` on the same contract digest before decomposition.
**Entry Point B — resume.** Read `GROUP-STATE.toml`, `SYNC-CONTRACT.toml` and `CONTRACT.md`. Verify member revisions, frozen digest and last checkpoint; resume there without repeating the audit. On drift stop for reconciliation.

Mode 2: in the local `openspec/changes/<id>/` bind proposal, capability deltas (English SHALL/MUST and `#### Scenario:`), design and tasks to the frozen contract. Run `vibe dialect check` then immediately `vibe change pin <mount>:<id>`. Complete local Gate F before `SYNC-WAVE-START`.
Mode 3: workers get `worker.md` and one revision-pinned packet only. Follow staged fixtures and the joint behavioral witness under the group protocol. No private steward discovery. In Overlay Stealth keep group state and scratch outside the upstream checkout.
At the Unified Owner Closure Gate, present `vos-verify` and `JOINT-WITNESS.md`. On approval, use `vos-archive`: `vibe change fold <mount>:<id>` folds and archives in one step. Never follow it with close.
