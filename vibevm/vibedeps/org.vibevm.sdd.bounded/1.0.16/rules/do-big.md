# Multi-domain high-uncertainty delivery

Use `*-do-big` (Process Carbon) in one repo or a hub for `3+` tightly coupled domains or volumes with O(N²) interaction risk,
or when reading code cannot establish latency, memory use, compiler/runtime API behavior or OS hook availability.
Name the Surface Anchor: the action that must feel effortless even with a deep engine behind it.
Pair a North-Star Master Plan with a load-bearing Wave 0 Vertical Slice that proves that action.
If Mode 1 finds one cohesive domain and no spike-worthy unknowns, recommend `*-do` instead of writing a Spine and dual plans.
For an unlocked `Wk` spanning `N >= 2` repositories in `MASTER-PLAN.md`, run its cross-repo boundary under [Multi-party group delivery](do-group.md).
Use [do-big.templates.md](do-big.templates.md) for record schemas, specialist briefs and ten Carbon traps.

## Lock transport, workspace and tree

Honor the owner's runner and transport restrictions throughout audit, spikes, dual planning, decomposition and wave coding.
Use only permitted pools, native helpers or manual handoffs. No quick lookup exceptions.
Keep canonical `git status` completely clean in Modes 1, 1.5, 2 and Mode 3 planning up to explicit dialect change staging.
Stop on unexpected writes; never hide them with ignores or Overlay Stealth.

Resolve `<repo-parent>/<repo-name>` from the primary checkout: normalize `git rev-parse --git-common-dir` to an absolute path
and use the parent of the shared `.git`, so linked `vibe wt` checkouts agree. For non-Git projects use the project directory.
Unless the owner supplies `workspace=<path>`, use `<repo-parent>/.vibe/campaigns/<repo-name>/<slug>/`:
`/data/git/test` maps to `/data/git/.vibe/campaigns/test/<slug>/`. Resolve all campaign paths below against that root.
Verify it is writable, on the same physical disk and wholly outside the repo. If not, ask for `workspace=<path>`; never volatile OS temp ($TMPDIR, %TEMP%) or a different mountpoint.
Keep probes clear of enclosing `.git` and `Cargo.toml` discovery; set `GOWORK=off` for a shared parent `go.work`.

## Choose the entry point

- **Entry Point A — new program.** Run Mode 1 → Owner Gate 1 → Mode 1.5 if needed → conditional Owner Gate 2 → Mode 2 → Owner Gate 3.
  On approval proceed immediately with Wave 0 from `SLICE-PLAN.md`: Mode 3 pin, decomposition and cold Gate F → optional Mode 4 →
  execution and end-to-end slice witness → Owner Fold/Closure Gate. Honor an explicit stop after dual planning or tree materialization.
- **Entry Point B — next wave or resume after compaction.** In one turn read `plan/CONTRACT.md`, `plan/SPINE.md`, `plan/SEAM-MATRIX.md`,
  `plan/MASTER-PLAN.md` and `plan/SLICE-PLAN.md` for `W0` or `plan/domains/*-PLAN.md` for later waves. Check `vibe change list`,
  inspect open changes and read any bound quickplan context. Stop on contract or Spine drift, stale pins or missing approval.
  Resume at the first unfinished step without repeating Modes 1–2 or reopening a pinned change. After `W(k-1)` closes,
  refresh from its evidence, pin and decompose only `Wk`, clear Gate F, execute, witness and present closure.

## Mode 1 — Matrix Audit & Synergy

Use [Mode 1: Audit](neon-audit.md). Factor the audit into two O(N) passes. Cap concurrent heavy helpers at 3–5; batch as needed.
Frame `audit/SCOPE.md`, `audit/GLOSSARY.md` and `audit/DOMAIN-MAP.md` with `D0..Dk`, docs, repo paths and candidate seams.
Record commit SHA, observed global gate exit codes and non-zero denominators in `audit/BASELINE.md`; an empty run proves nothing.
Keep build/test probes out of the tree: set `CARGO_TARGET_DIR` to `<campaign-workspace>/audit/target-probe/` and pass `--locked`.
For untracked lockfiles or gates that write in-tree, use a disposable out-of-repo copy. Prune `target-probe/` after recording results.

1. **Vertical Reality.** Run 2–4 parallel read-only Domain Scouts. In `audit/scout-<domain>.json` distinguish `missing` from
   `internal-unwired`, trace strict readers and goldens, and list claims static inspection cannot settle under `unknowns`.
2. **Horizontal Synthesis & Critique.** Give all scouts' returns to parallel read-only reviewers. The Synergy & Spine Synthesizer
   writes `audit/synergy-spine-draft.md`: N-to-1 compressions, candidate Spine, draft seams, surface gaps and a Wave 0 candidate.
   Run a Cross-Volume Consistency Auditor (`audit/consistency.md`) and Surface-to-Engine System & UX Skeptic (`audit/system-skeptic.md`).
   An optional cross-model Peer Architect gets one round of Bounded Debate, `<= 30` lines in `audit/peer-architect.md`.

**H-Audit.** Require Evidence Quorum: verify `path::item`, `doc#heading` or `command -> output` for each claim.
Dispose every finding in `audit/TRIAGE.md`; require verified counter-evidence to reject one.
In `audit/UNCERTAINTY-LEDGER.md` score each assumption by Uncertainty (1..3) x Blast Radius (1..3).
Mark `SPIKE-REQUIRED` for `U x B >= 6` or `B == 3` with `U >= 2`.
Write a three-tier `audit/DECISION-SHEET.md`: Tier 1 Spine and global bets, Tier 2 Wave 0 target and boundary,
Tier 3 domain-local Wave 1..N forks with `Recommended` defaults the owner can approve together or defer behind named Spine seams.

**Owner Gate 1 — Architecture & Direction Freeze.** Record explicit human decisions on every Tier 1–2 fork and authorization for required spikes.
Apply the [Product freeze](neon-audit.md#product-freeze) control-level table before advancing to spikes or dual planning.

## Mode 1.5 — Pre-Production Technical Spikes

Skip to Mode 2 if no row is `SPIKE-REQUIRED`. Otherwise write `spikes/SPIKE-PLAN.md` and issue `spikes/<SPIKE-ID>/BRIEF.md`
with a falsifiable hypothesis, numeric pass/fail threshold, time/turn cap and architectural Plan B for each probe.
Run `<= 4` Spike Runners in parallel. Confine each experiment to `<campaign-workspace>/spikes/<SPIKE-ID>/work/`;
the canonical repo stays read-only. Apply the parent workspace lock above. Require real commands and raw ms, MB, API resolution
or hook output in `spikes/<SPIKE-ID>/RECEIPT.md`; reject thought experiments and simulated sleeps.
Return `CONFIRMED`, `CONFIRMED-WITH-CONSTRAINTS`, `FALSIFIED` or `BLOCKED-ENV` (including missing offline tools).
Recheck clean `git status` after each run. Once the lead verifies the receipt, prune heavy `work/target/` or `work/node_modules/`
caches only; keep probe source and receipt. Record verified thresholds, constraints and activated Plan B choices in `spikes/SPIKE-SUMMARY.md`.
Reopen **Owner Gate 2** only when `FALSIFIED` or `BLOCKED-ENV` invalidates a Gate 1 product bet. Resolve it before planning.

## Mode 2 — Dual-Plan Architecture

**P0 — Lock Spine & Seam Matrix.** The lead consolidates owner selections in `plan/CONTRACT.md` and measured design constraints in `plan/DESIGN.md`.
In `plan/SPINE.md` define canonical schemas, invariants and N-to-1 compressions no domain may reinvent.
The Surface-to-Engine Forcing Table pushes latency, memory and token budgets from the Surface Anchor down through each layer.
Apply Zero-Throwaway Embedding (`Slice -> Master Plan`): ship real `v0.1` Spine subsets with extension sockets for `W1..Wn`;
no static JSON stand-ins or throwaway core prototypes.

Write `plan/SEAM-MATRIX.md` as an O(N) producer-to-consumers table separating Wave 0 subsets from Waves 1..N scope.
Forbid unlisted coupling. Within the contract resolve conflicts by authority:
`SPINE.md > SEAM-MATRIX.md > DESIGN.md > MASTER-PLAN.md / SLICE-PLAN.md > domains/*-PLAN.md > waves/*/entries/*`.

**P1 — Domain Sub-Plan Architects.** Parallel repo-read-only helpers write `plan/domains/<DOMAIN>-PLAN.md`.
Anti-Template Law: derive from domain physics, never clone sibling tables or duplicate Spine prose. Bind interfaces only by Seam ID.
Give each capability a `CAPABILITY-ID`, `W0..Wn` wave and `S|M|L` size. Return missing seams to the lead.

**P2 — Assemble both plans.** Reconcile new seams in Spine and matrix first. Build `plan/MASTER-PLAN.md` with the full `W0..Wn`
roadmap, acyclic cross-domain capability DAG and fallback joints. In `plan/SLICE-PLAN.md` trace one thin Wave 0 steel thread
from the deepest engine through every layer to the Surface Anchor. Specify its observable proof.

**F0-Carbon — independent challenge.** A fresh Dual-Plan & Seam Skeptic (cross-model when available) attacks all Mode 2 artifacts
in `plan/research/DUAL-PLAN-SKEPTIC.md` on `potemkin-slice`, `slice-bloat`, `corner-paint`, `seam-clash`, `orphan-engine`,
`budget-bust`, `domain-blindspot` and `unspiked-risk`. Log internal choices in append-only `plan/research/DECISIONS.md`.

**P3 — Reconcile & mechanically validate.** Fix valid findings in place; reject only with verified counter-evidence.
Check globally unique capability definitions, resolved dependencies, no cycles and no `Wk` dependency on `Wm` for `m > k`.
Check one producer and at least one consumer per seam. Every slice capability must be `W0` in the master, every layer must
have a real `W0` capability and every promised surface action must have a forcing row.

**Owner Gate 3 — Dual-Plan Sign-Off.** Present both plans, proof, risks and validation in `<= 30` lines. Await explicit approval before Mode 3.

## Mode 3 — Per-wave SDD pinning and horizon-graded decomposition

Unlock one wave at a time, `W0` first. Leave later waves as Capability Blueprints until their predecessors fold or close in place.
Refresh `audit/BASELINE.md` and `plan/DESIGN.md` with empirical deltas first. Stage one authentic dialect change per wave per repo:

- `vibesdd`: `vibe change new`, record intent and acceptance, then `vibe change op ... --pin` (`add-doc` before `add` for new docs).
- `vibeopenspec`: author `openspec/changes/<wave-id>/` with `proposal.md`, `specs/` (English `SHALL`/`MUST` and `#### Scenario:`),
  `design.md`, `tasks.md`. Run `vibe dialect check`, then `vibe change pin <mount>:<wave-id>`.
- `vibespeckit`: author `specs/<feature>/{spec,plan,tasks}.md`; validate with `vibe dialect check --json` and `vibe units --space change`.
  No sidecar pin, baseline finalizer or archive step.

Run [Mode 2: Decompose](neon-decompose.md) into `waves/<WAVE-ID>/entries/`. Require `<= 500` changed lines per entry,
disjoint parallel writes, fail-before/pass-after checks with a zero-test wrapper and pairwise disjoint phase, group and entry IDs.
End every Wave 0 stream with an End-to-End Vertical Slice Integration Entry exercising the real path across all layers.
Obtain fresh cold Gate F entry review and clear findings before execution.

## Mode 4 — Optional quickplan tree materialization

With `org.vibevm.sdd/quickplan` installed and bound, follow [with-quickplan.md](with-quickplan.md) and `steward-campaign`.
Preview with `render_tree.py`, back up `plan.toml`, then splice into the exact user-local steward context:

- `COVERAGE-SKELETON`: add `[[mandate]]` rows, a campaign, `kind = "phase"` for every wave and `kind = "group"` for every master capability upfront.
  Use `zoom = "summary"` on distant waves and `depends_on = []` with `completes_after` on containers to avoid deadlocks.
- `ZOOM-RULE`: as each wave decomposes, insert `kind = "atom"` children with `read_paths`, `write_paths` and `acceptance` under existing groups.
  Never convert an atom to a group. Refresh `steward-tree`, `steward-goal` and `steward-parallel`.

Without a binding use portable `waves/<WAVE-ID>/entries/` directly; neither seek nor create private steward files.

## Wave execution and Owner Fold/Closure Gate

Run ready packets via [The list](lead-bounded.md#the-list) and [worker.md](worker.md).
If the wave edits `specmap.toml`, rerun `vibe install` first to refresh `.vibe/specmap-authority.json`.
Independently verify the
[Behavioral witness](lead-bounded.md#behavioral-witness), the Wave 0 end-to-end steel thread and, wherever `specmap.toml` exists,
`vibe specmap --check --with-change <ID>`. Present a read-only closure preview; wait for human approval before closure.

- `vibesdd`: preview `/vibe-fold` (`review` and `fold --plan-only`); after approval run `vibe change fold <id>`, refresh specmap if configured, then `vibe change close <id>`.
- `vibeopenspec`: present `vos-verify` and witness; after approval run `vibe change fold <mount>:<id>` (`vos-archive`) once. Never follow with `close`.
- `vibespeckit`: present `vsk-analyze` and witness; verify in place without `fold` or `close`.

Leave `SPINE.md` and `MASTER-PLAN.md` ready for Entry Point B on `W(k+1)`.
