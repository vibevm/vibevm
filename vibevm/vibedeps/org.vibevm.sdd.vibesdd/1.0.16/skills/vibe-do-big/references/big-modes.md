# Process Carbon: deliver one wave at a time

## Check the lane before dispatch

Resolve `flow:org.vibevm.sdd/bounded` from the consumer's `vibe.lock` (`=1.0.16`). Match the installed manifest (kind, group, name, version) and content to that single locked row. Verify the slot against `vibe.lock` via `.vibe-slot.toml` (`source_hash` and per-file `sha256` entries) or `vibe check`. Read these cards relative to its slot:

```text
rules/decomposing.md
rules/do-big.md
rules/do-big.templates.md
rules/neon-audit.md
rules/neon-decompose.md
rules/lead-bounded.md
rules/worker.md
```

Refuse delegation on missing or incompatible inputs. Honor the owner's helper and transport restrictions in every mode, including audits and reviews. Never substitute another transport.

Resolve `git rev-parse --git-common-dir` to the primary repository, not a linked checkout. Unless given `workspace=<path>`, use `<repo-parent>/.vibe/campaigns/<repo-name>/<slug>/` (for `/data/git/test`, use `/data/git/.vibe/campaigns/test/<slug>/`). Verify even overrides: same physical disk, wholly outside the repository and its worktrees, never volatile OS temp ($TMPDIR, %TEMP%) or a different mountpoint. Keep `audit/`, `spikes/`, `plan/` and `waves/` there. Require 100% clean canonical `git status` throughout Modes 1, 1.5 and 2; stop on drift.

With optional `org.vibevm.sdd/quickplan@1.0.16`, bind the `steward-campaign` worktree and project a `COVERAGE-SKELETON` across `W0..Wn` after Gate F. Keep distant `W1..Wn` at `zoom = "summary"`; apply `ZOOM-RULE` to expand only active `Wk` to `atom` leaves. Otherwise use portable `plan/` and `waves/` without private steward discovery.

## Entry Point A — new program through Wave 0

1. **Mode 1 — Matrix Audit.** Run O(N) vertical domain scouts plus horizontal Synergy & Spine Synthesizer, Consistency Auditor and Surface-to-Engine Skeptic reviews. Add a cross-model Peer Architect only if permitted. In `audit/`, score uncertainty U and blast radius B in `UNCERTAINTY-LEDGER.md`: `U x B >= 6` or `B == 3, U >= 2` means `SPIKE-REQUIRED`. Present the 3-Tier `DECISION-SHEET.md` at **Owner Gate 1**. Wait for explicit decisions and record them in that sheet under `audit/`.
2. **Mode 1.5 — Spikes.** Skip if none required. Under `spikes/`, give each spike a `BRIEF.md`, isolated `work/` and `RECEIPT.md` with reproducible evidence. Verify receipts before pruning heavy build directories in `work/`. Consolidate results in `SPIKE-SUMMARY.md`. Reopen product decisions at **Owner Gate 2** only if a spike falsifies a Gate 1 bet.
3. **Mode 2 — Dual-Plan.** Under `plan/`, lock `CONTRACT.md` with Gate 1–2 decisions and spike receipts. Link caller surfaces to engine behavior in the `SPINE.md` Surface-to-Engine Forcing Table. Map boundaries in `SEAM-MATRIX.md`, write domain sub-plans under the Anti-Template Law and outline `W0..Wn` blueprints in `MASTER-PLAN.md`. Detail a zero-throwaway Wave 0 in `SLICE-PLAN.md`. Clear the F0-Carbon 8-axis skeptic review and mechanical embedding checks. Obtain **Owner Gate 3** approval and freeze the plan. Stop here for planning only.
4. **Mode 3 — Wave 0.** Unlock `W0` and follow the staging and execution rules below. Do not stage later blueprints.

## Entry Point B — next wave Wk or resume

Read `CONTRACT.md`, `SPINE.md`, `SEAM-MATRIX.md` and `MASTER-PLAN.md` under `plan/`. Run `vibe change list`. Verify frozen revisions and Gate 3 approval; skip Modes 1–2. For `Wk` after `W0`, require `W(k-1)` folded and closed. Refresh `BASELINE.md` and `DESIGN.md` from actual folded results before delivery.

If `Wk` already has an open change, run `vibe change check ID`, inspect intent, acceptance, retained work and every pin against the refreshed baseline. Route amendments or missing or stale pins to `/vibe-change`; never silently repin or duplicate the change. Otherwise stage the newly unlocked wave. Resume only unfinished work after fresh review.

## Mode 3 and execution — both entries

**One unlocked wave = one native VibeSDD change.** For a new wave run `vibe change new`, write wave intent and acceptance, then stage operations with `--pin` (`add-doc` before `add` for new documents). Record the outward change ID on the bound campaign phase/node if present.

Decompose only the active wave, ending with an End-to-End Vertical Slice Integration Entry. A fresh cold **Gate F** reviewer must clear contract coverage, pins, packet boundaries, dependencies and tests before release. Resolve objections and repeat review. Expand the optional quickplan wave group, then dispatch only ready revision-pinned packets with `worker.md`.

## Verification and wave closure

Independently verify caller-visible behavioral witnesses, including the full end-to-end steel thread on Wave 0. When `specmap.toml` exists, run `vibe specmap --check --with-change ID`. Retain tested revisions, results and gaps.

Preview `/vibe-fold` with `vibe change review ID --against REF --with-coverage` and `vibe change fold ID --plan-only`. Show the exact delta and evidence. Stop for explicit owner approval; preview again on drift. Only then run `vibe change fold ID`, verify the result, refresh any configured specmap and run `vibe change close ID`.
