---
name: vos-do-big
description: Deliver a high-uncertainty or multi-domain OpenSpec program via spikes, dual-plan and wave changes.
---

Identify the source mount, implementation checkout, revision and campaign workspace. For one domain with zero spikes downshift to `vos-do`; compose a cross-repository wave with `vos-do-group`.
Match `flow:org.vibevm.sdd/bounded@1.0.16` to a unique consumer lock row. Verify installed manifest identity, version and package digest. Open `flow:org.vibevm.sdd/bounded#rules/do-big.md` and `flow:org.vibevm.sdd/bounded#rules/do-big.templates.md` plus `neon-audit.md`, `neon-decompose.md`, `lead-bounded.md` and `worker.md` from that slot. If unavailable, offer `vos-propose` → `vos-apply` → `vos-archive` instead.
Only for explicitly requested epic/wave execution-tree projection (`steward-campaign`), verify optional `flow:org.vibevm.sdd/quickplan@1.0.16` the same way. Otherwise use portable `plan/` and `waves/` artifacts.
Default to the same-disk sibling `<repo-parent>/.vibe/campaigns/<repo-name>/<slug>/` resolved from the primary repository parent. Keep `audit/`, `spikes/`, `plan/` and `waves/` there, outside the repository and any Overlay Stealth upstream checkout, never volatile OS temp ($TMPDIR, %TEMP%) or a different mountpoint. Keep `git status` clean through Modes 1, 1.5 and 2.

**Entry Point A — new program.** Run Mode 1 Matrix Audit with O(N) domain scouts, Synergy & Spine Synthesizer, Consistency and Surface-to-Engine Skeptic. Write `UNCERTAINTY-LEDGER.md` and the 3-Tier `DECISION-SHEET.md` under `audit/`. Stop on kill or unresolved Tier 1–2 forks. Freeze `CONTRACT.md` only on explicit approval at Owner Gate 1.
Run only authorized Mode 1.5 Spikes under `spikes/`. Verify each `RECEIPT.md` before pruning heavy `work/` build caches. Return for Gate 2 only if a spike falsifies a Gate 1 bet.
Mode 2 Dual-Plan: under `plan/` write `SPINE.md`, `SEAM-MATRIX.md`, domain sub-plans, `MASTER-PLAN.md` (W0..Wn) and a zero-throwaway Wave 0 `SLICE-PLAN.md`. Run the 8-axis `F0-Carbon` skeptic and obtain Owner Gate 3 approval. Stop here for planning-only requests.
**Entry Point B — next wave `Wk` or open wave change.** Read frozen `SPINE.md`, `SEAM-MATRIX.md` and `MASTER-PLAN.md` plus `vibe change list`. Skip Modes 1–2 and refresh baseline and design deltas after prior folds. For an open wave change, pass `vibe dialect check` and verify `vibe-change.toml` pins against the current basis. Stop on missing or stale pins; never silently repin.

**1 unlocked wave = 1 OpenSpec change.** For a new wave author vanilla OpenSpec 2.2 `proposal.md`, capability deltas (English `SHALL`/`MUST` and `#### Scenario:`), `design.md` and `tasks.md` under `openspec/changes/<wave-id>/`. Pass `vibe dialect check`, then immediately run `vibe change pin <mount>:<wave-id>`. Stop on failure.
Clear a fresh cold Gate F (`neon-decompose.md`) for each wave. End W0 with an End-to-End Vertical Slice Integration Entry. In Mode 3 follow `lead-bounded.md` and obey all owner transport bans. Dispatch only `worker.md` and one revision-pinned packet per worker; no private steward discovery.
Independently verify caller-visible behavioral witnesses on the candidate revision. When `specmap.toml` exists also run `vibe specmap --check --with-change <mount>:<wave-id>`.
At the Owner Fold Gate present `vos-verify` and the witnesses. Only on approval run `vos-archive`: `vibe change fold <mount>:<wave-id>` once. Never follow it with `vibe change close`.
