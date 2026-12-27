---
name: vsk-do-group
description: Coordinate a cross-repository wave for the local Spec Kit feature.
---

Match `flow:org.vibevm.sdd/bounded@1.0.16` to exactly one consumer lock row and verify the installed slot identity, version and digest. Open `flow:org.vibevm.sdd/bounded#rules/do-group.md` there. Stop if unavailable.
Resolve `routing=<driver-id>` using `flow:org.vibevm.sdd/bounded#rules/routing/DRIVER-CONTRACT.md`; use `do-group.templates.md`, `do-group-topology.md` (who may send what to whom; the usual start is the owner pairing agents directly) and `do-group-flow.md` (makers and checkers, packets, liveness) from the same rules directory. As hub, confirm driver, roster and decisions with the owner; as an invited peer, reply once to the pinned hub without prompting the owner. Stop on ambiguous routing.

**Entry Point A — new wave.** Record member repositories, roles, revisions and locks in `GROUP-STATE.toml`. Check baselines, counter-audit the interface and bring one decision sheet to the owner. Require unanimous `T0-FROZEN` on the approved contract digest.
**Entry Point B — resume.** Read `GROUP-STATE.toml`, `SYNC-CONTRACT.toml` and `CONTRACT.md`; verify member revisions, contract digest and last completed checkpoint. Resume that stage without repeating the audit; stop on drift.

Mode 2: bind `specs/<feature>/{spec,plan,tasks}.md` by selected mount, feature, revision and content digest. Validate with `vibe dialect check --json` and `vibe units --space change`. Clear local Gate F using `neon-decompose.md` before `SYNC-WAVE-START`.
Mode 3: workers receive `worker.md` and one revision-pinned packet only; no private steward discovery. Follow staged fixture and joint witness checks. In Overlay Stealth keep group records and scratch outside the upstream checkout.
At the Unified Owner Closure Gate present `JOINT-WITNESS.md` and `vsk-analyze`; verify completed tasks against observed behavior in place. Leave the feature directory intact; no sidecar or baseline finalizer.
