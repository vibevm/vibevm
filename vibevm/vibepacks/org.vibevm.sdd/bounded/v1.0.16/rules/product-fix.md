# Continuous live product audit

Use `*-fix` to audit live product journeys, locate failures and prepare separate delivery waves. Copy [audit records](product-fix.templates.md) only as needed.

## Five invariants

1. **Live-Evidence Only.** Score Q1–Q6 from the running UI, shipped binary or live stand. Source, specs and mockups suggest probes; none earns a verdict.
2. **Epistemic Firewall.** Keep traces, oracles, failures and identities in `private/`. Only scrubbed `blind/` frames and neutral events may cross. No `visible_summary`. The driver precomputes `manifest_sha256`; Blind Critics get no shell inspection, repository access or prior context; only the final completion signal is allowed.
3. **Technical Effect Witness != UX Verdict.** Action != Outcome. Require 1 Happy + 3 Unhappy at minimum per journey: success on applicable targets plus cold start, denial or invalid input, and interruption with recovery. Prove the effect independently of Q6.
4. **N >= 1 surface owners.** One owner can drive a single repo, never judge their own capture. For multiple owners or repositories use [group routing](do-group.md) for binding, votes and barriers. Keep reviewers independent. Respect transport and helper restrictions; stop if isolation cannot be guaranteed.
5. **Cold-Start + Incremental.** Give each surface stable identity and map changes to it. Preserve closed cycles and append history to `registry/debt-ledger.toml`; never erase a failure after a green rerun.

## Workspace & Purity Lock

Resolve the primary repo via the Git common directory. Use `<repo-parent>/.vibe/campaigns/<slug>/` or explicit `workspace=<path>` on durable storage. Resolve links; reject locations inside any product repo, worktree or upstream mount. Keep product repos 100% read-only throughout. Check clean status and HEAD at entry and each barrier; stop on drift. Build from pinned exports outside the repos. Isolate accounts, storage, caches and sessions per target. Use neutral temp profile names without `pilot`, `audit`, `test` or target IDs. Never inject policy or diagnostic overrides into a clean public run.

## Entry Point A — Cold-Start Cycle 1

**Mode 0 — Inventory.** Create `GROUP-STATE.toml`, `audit/SCOPE.md`, `audit/BASELINE.md` and `cycles/cycle-001/CYCLE-STATE.toml` (`new`, `full`). Bind owners to repos, dialects, revisions and surfaces. Enumerate entry routes, roles, forbidden states, target rules, journeys and dependency edges. Count unique atomic `kind="surface"` rows only; `kind="group"` is navigation. Record missing mandatory surfaces as gaps, never N/A.

**Anti-Hardcoded-Profile Guard.** Personas (T1/T2/T3) are evaluation lenses and named knob presets. Never encode them as profile enums or branches in product code. D7 scenarios and implementations MUST compose each target behavior from independent build, deploy or runtime knobs.

## Entry Point B — Incremental Cycle N+1 or resume

Resume an open cycle only with matching pins, digests and approvals. Restore locks and attempt history; continue at the first incomplete gate. Never infer scope from `campaign_entry`. For a new `delta` cycle link the closed parent. Diff each `last_audited_sha` against the proposed pin, including both sides of renames. Match `code_globs`; list unmatched paths as `UNMAPPED` and assign or explicitly disposition them before freeze. Include new routes, changed rules, connected journeys, open debt, claimed fixes and regression controls. Fall back to full inventory on missing baselines or unreliable maps. Report delta and global denominators separately. Advance only witnessed surfaces' pins.

## Mode 1 — Audit and Owner Gate 1

Draft `CONTRACT.md` and the six registries. A Cold Skeptic challenges omissions, role conflicts, effect oracles, isolation, cost and sampling. Record objections, counterevidence and unresolved choices on `audit/DECISION-SHEET.md`. Stop for explicit Owner Gate 1 decisions on scope, policy, budget and pilot. Publish `T0-DRAFT` in `SYNC-CONTRACT.toml` with revision and contract/registry hashes. Require every pinned owner to verify and approve the same bytes before `T0-FROZEN`. Changes invalidate votes.

## Mode 2 — Read-Only Pin and Calibration Pilot

Record `frozen no-change` per repo, branch, SHA and planned case IDs. Release only after all pins agree. Serialize stand, build and capture locks by holder, run, generation and release condition.

**Shared Live Stand Lease.** While Consumer holds the cross-repo baton, Producer may develop and test surgical fixes only in isolated fixtures or containers. Never restart or mutate the shared stand until Consumer returns the baton.

Before capture resolve the validator from the installed projection or canonical package, from repo root:

```sh
v=vibevm/vibedeps/org.vibevm.sdd.vibesdd/1.0.16/skills/vibe-fix/scripts/firewall_check.py
[ -f "$v" ] || v=vibevm/vibepacks/org.vibevm.sdd/vibesdd/v1.0.16/skills/vibe-fix/scripts/firewall_check.py
[ -f "$v" ] || exit 1
```

**Seed Realism Rule.** Live drivers MUST seed realistic, human-readable titles and short descriptions. Bare IDs and empty descriptions make critics judge fixture quality instead of the UI. Upstream stubs MUST reply realistically, never echo raw `<system-reminder>`, `<host-instructions>` or internal prompts into the UI. For each request also audit the raw outbound wire body before parsing: log deterministic `raw_has_<forbidden_token>` booleans for prompt, brand and path leaks in `private/technical-witness.json`.

**Multi-Domain Coexistence Probe.** For shared tables, queues or caches, live captures and paired integration tests MUST list and read each domain while sibling domains simultaneously have active or pending records.

**Pre-Flight Bundle Digest Gate:** compare hashes of live served assets with the build from pinned HEAD, including embedded bundles. Record binary, stand and asset digests. Stop on mismatch. Exercise 3–4 pointed cases across clean start, positive effect, denied counterpart and recovery. Use the same reveal as the sweep. For native OS dialogs outside the renderer capture the desktop root window in an isolated session; inspect for leaks. Measure time, storage and review cost; recalibrate with the owner before expanding beyond budget.

## Mode 3 — Full Sweep of the approved scope

Before each run pin `expected_visible_transition`, `expected_effect`, `forbidden_effect` and `oracle_ref`. Record PASS, FAIL, BLOCKED or INCONCLUSIVE privately; prove absence with a working positive control. Preserve every attempt including aborts under `captures/<run>/private/<attempt>/`. Pass each edge by sequenced `handoff.json` with previous digest, pins and ACK/NACK. Stop on broken continuity.

**Two-Stage Blind Reveal.** Scrub pixels, filenames, metadata and path hints. Validate the manifest and hashes before release; keep the complete manifest with the driver until predictions are locked.

1. **Stage 1 — cold perception.** Show only goal and before frame. Lock next action, expected result and confidence (unknown allowed). Reveal actual action, timing and after frame; record the first impression before explaining rules.
2. **Stage 2 — Target Lens.** Supply only user-facing target and role rules. Cite step and frame for Q1 value (0–3), Q2 continuation (CLEAR/PARTIAL/DEAD_END), Q3 forbidden elements (X with rule ID), Q4 blockers (P0), Q5 improvements (P2) and Q6 (REBUILD/RAW/USABLE/COHESIVE). Return `NEEDS_CAPTURE` for missing evidence; recapture and rehash. Mark leaks UNBLINDED and repeat with a fresh critic. Count only BLIND_VERIFIED reviews bound to the digest.

## Anti-Constructor Root-Cause Synthesis

In `SYNTHESIS.md` group symptoms by broken user outcome across seams, not by component. Challenge each proposed cause against private effects and contrary frames. Map every finding and workaround to debt, reasoned rejection or owner-accepted risk with expiry. Rank Wave 0 blockers, Wave 1 repairs and Wave 2 polish. Publish a blind-only `REPORT.html` heat map with relative frame links, explicit gaps and reviewed vs available counts.

**D7 — dialect-ready handoff.** Partition open debt exactly once across `handoff/<cluster>/`. Run the BRIEF ↔ SCENARIOS Contradiction Check: compare every Non-Goal in `BRIEF.md` with every WHEN/THEN in `SCENARIOS.md`. Verify exact config names, case and every `TARGET-REPOS.toml` glob against at least one file in the pinned repo. Mark unresolved forks `needs_owner_policy_choice = true`; hold binding SHALLs until Owner Gate 2 decides. Regenerate affected packets and repeat checks before release.

**Seed Scope Rule.** D7 `TARGET-REPOS.toml` projected from UI `surfaces.toml` is a starting point. Delivery Mode 1 Audit MUST inspect CSS and themes, gateway/BFF allowlists, backend handlers and storage. Expand the repo roster (`N -> N+1`) as needed before `T0-DRAFT`.

**D8 — Curated Non-Combinatorial PMI Registry.** Select representative high-value journeys for the Demo/Presale Pack and reproducible positive, negative and recovery cases for the Acceptance/QA Pack. Link stable cases to evidence and debt IDs. Exclude blocked demos; keep failure and retest criteria in QA.

## Pre-Gate-2 Cold Skeptic Spot-Check and Owner Gate 2

A fresh skeptic checks the denominator, evidence scope (frames actually inspected), `private/` attempt chronology (S-02), control pairs, report isolation, D7 contradictions, glob matches and D8 links. Resolve objections and obtain each owner's sign-off. Present choices, residual risks, costs and waves to the human. Stop for explicit approval; record the approved revision. No audit authorizes implementation. Release only separately authorized delivery campaigns. Close debt only on live paired retest with new evidence; append reopen events on regression.

## Authorized remediation and retest

**Immediate Spec Reconciliation.** If Mode 3 surfaces a behavioral nuance, resolve the intended behavior with the owner, reconcile the OpenSpec scenario with verified behavior and rerun `vibe change pin` before dependent work or final acceptance.

**Merged Integration Gate & Display-vs-Wire Value Guard.** After cherry-picking parallel UI packages, run the full merged UI/E2E suite before building live stands. Even file-disjoint changes can break a shared dictionary contract. Localization helpers format visible text ONLY. NEVER pass their output into `<select value=...>`, option values, wire payloads or state keys. Keep `value={r.action}` and translate only the displayed label.

**Mandatory Pre-Report Live Paired Smoke.** In delivery Mode 3, implementers fixing UX debt MUST visually inspect live open and locked knob combinations before reporting readiness. Look for controls still enabled under lock even when type checks and unit tests pass. Only an independent Blind Critic can confirm UX closure.

**First-Shot Zero-X/P0 Closure.** When Pre-Report Live Paired Smoke clears visual defects before capture and all Round 1 Blind Critics pass with `0 X` and `0 P0`, record the first-pass result and defects caught before capture in telemetry. No Round 2 is needed.

**Dynamic PMI Verification.** After each wave, before acceptance, run `firewall_check.py pmi <root> <pmi-registry.toml>` on the current registry, preserving frozen snapshots. Check every case's `debt_ids` against `registry/debt-ledger.toml`: no open debts means `READY_CLEAN`, any open Wave 0 debt means `BLOCKED_BY_WAVE0`, otherwise `READY_WITH_CAVEATS`. Correct any `readiness_status` or `[summary]` drift and rerun.

**Surgical Re-Verify Loop.** **Scoped Surgical Re-Capture:** If the Round 1 Blind Critic passes other surfaces and localizes X/P0 defects to specific frames, preserve passed verdicts, capture and review (`r1`). Fix only those defects and repeat paired smoke. Only if unaffected surfaces remain unchanged and the full automated regression suite passes may Round 2 re-capture, hash and submit just affected frames plus paired negative controls in a new `blind/` packet to a fresh Blind Critic (`r2`). Otherwise repeat the full sweep.

## Continuous Improvement Telemetry Loop

During remediation append real friction to `telemetry/<campaign>.md` as it occurs. After each wave review what worked, missed assumptions and rework with owners. Turn recurring failures into proposed checks or template changes and validate them next cycle without rewriting frozen evidence.
