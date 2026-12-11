# High-uncertainty program records and role briefs

Copy only the records needed at the current [delivery gate](do-big.md). Replace placeholders before dispatch.

## Campaign workspace layout

Resolve from the primary repo parent, even in a linked checkout. For example, `/data/git/test` uses
`/data/git/.vibe/campaigns/test/<slug>/`. Keep the workspace outside the repo on the same physical disk, never volatile OS temp ($TMPDIR, %TEMP%) or a different mountpoint.

```text
<repo-parent>/.vibe/campaigns/<repo-name>/<slug>/
  audit/
    SCOPE.md  GLOSSARY.md  DOMAIN-MAP.md  BASELINE.md
    scout-<domain>.json  synergy-spine-draft.md  consistency.md  system-skeptic.md  peer-architect.md
    UNCERTAINTY-LEDGER.md  TRIAGE.md  DECISION-SHEET.md
  spikes/
    SPIKE-PLAN.md  SPIKE-SUMMARY.md
    <SPIKE-ID>/{BRIEF.md,work/,RECEIPT.md}
  plan/
    CONTRACT.md  SPINE.md  SEAM-MATRIX.md  DESIGN.md  MASTER-PLAN.md  SLICE-PLAN.md
    domains/<DOMAIN>-PLAN.md
    research/{DUAL-PLAN-SKEPTIC,DECISIONS}.md
  waves/<WAVE-ID>/{entries,research}/
```

Once the lead verifies `RECEIPT.md`, prune heavy build caches such as `work/target/` and `work/node_modules/`.
Retain the source, inputs and evidence needed to reproduce the measurement.

## audit/UNCERTAINTY-LEDGER.md

| ID | Domain / Seam | Unproven Assumption | U (1-3) | B (1-3) | Score (U x B) | Action |
| --- | --- | --- | --- | --- | --- | --- |
| U-01 | Index / S-01 | Incremental type-graph query p95 < 80 ms on 20k LoC | 2 | 3 | 6 | SPIKE-REQUIRED: SPIKE:#SPK-01 |

## audit/DECISION-SHEET.md (3-Tier structure)

### Tier 1 — Spine & Global Bets

- Bet `<ID>`: `<shared invariant or product promise>`; evidence `<locator>`.
- Options and consequences: `<choice → affected domains, cost, risk>`.
- Owner selection: `<answer>`; authorized spikes: `<IDs and caps>`.

### Tier 2 — Wave 0 Vertical Slice Boundary

- Surface Anchor: `<actor, action, observable result and budget>`.
- Included engine path and seams: `<IDs>`; explicitly excluded: `<scope>`.
- Proof: `<real input → externally visible result>`; owner selection: `<answer>`.

### Tier 3 — Domain-Local Wave 1..N Forks (with Recommended defaults)

| Fork | Domain / Wave | Recommended | Trade-off | Owner selection or deferral seam |
| --- | --- | --- | --- | --- |
| `<ID>` | `<domain / wave>` | `<default>` | `<cost vs alternative>` | `<answer or Seam ID and revisit trigger>` |

## spikes/<SPIKE-ID>/RECEIPT.md

```text
Spike: <ID> / ledger row <ID> / baseline <SHA>
Verdict: CONFIRMED | CONFIRMED-WITH-CONSTRAINTS | FALSIFIED | BLOCKED-ENV
Hypothesis & Numeric Threshold: <input, metric, limit, pass rule, cap>
Exact Commands & Environment: <working directory, tool versions, platform, invocations, exits>
Measured Numbers & Raw Evidence: <samples, units, output or blocker diagnostic>
Discovered Constraints: <valid range, exclusions, missing prerequisites>
Impact on SPINE.md / DESIGN.md or Plan B: <affected seam, fallback, Gate 1 bet at stake>
```

## SPINE.md forcing table

| Surface Action | End-to-End Budget | Required Seams | Wave 0 Proof | Waves 1..N Full Target |
| --- | --- | --- | --- | --- |
| `<action>` | `<ms, MB, tokens>` | `<IDs and allocations>` | `<scenario and measurement>` | `<scale and bounds>` |

## plan/SEAM-MATRIX.md

| Seam ID | Producer | Consumer(s) | Canonical Contract in SPINE.md | Budget & Invariant | Wave 0 Subset | Waves 1..N Full Scope |
| --- | --- | --- | --- | --- | --- | --- |
| `<ID>` | `<domain>` | `<domains>` | `<section>` | `<limit and guarantee>` | `<real first variant>` | `<extensions>` |

## plan/MASTER-PLAN.md
- Waves W0..Wn: <outcome and unlock condition per wave>
- Cross-domain `CAPABILITY-ID` DAG: <prerequisite → dependent, owning domain and wave>; verify acyclic order.
- Seam coverage: <Seam ID → producer, consumers and first integration wave>
- Fallback joints: <trigger → alternative and affected capabilities>

## plan/SLICE-PLAN.md (Wave 0)
- Surface Anchor: <caller input → end-to-end scenario → observable result>
- Real `W0` capability subset: <CAPABILITY-ID and behavior at every layer>
- Extension sockets for `W1..Wn`: <seam → later variants>
- Automated steel-thread proof: <command and expected caller-visible result>

## Portable zero-test check wrapper
```sh
bash -c 'out=$(<test-cmd> 2>&1); rc=$?; printf "%s\n" "$out"; [ "$rc" -eq 0 ] && printf "%s\n" "$out" | grep -Fq "<non-zero pass marker>"'
```

## Specialist role briefs

Supply the exact read list, workspace, authorized transport, time limit and return channel with each brief.

### Synergy & Spine Synthesizer (Mode 1)

```text
##subagent-quiet-clause
STRICT LOCK: READ-ONLY ON CANONICAL REPO <REPO_PATH> @ <SHA>
Read <scope, glossary, domain map, baseline and scout returns>. Cite a locator for each claim.
Write only audit/synergy-spine-draft.md in the campaign workspace. Separate observations from proposals.

1. N-to-1 Synergy Compressions
   Identify repeated mechanisms, beneficiaries, shared implementation and work removed.
2. Candidate Shared Spine
   Name canonical types, invariants, owners and conflicts that require an owner decision.
3. Draft Seam Matrix
   Bind each producer to all consumers. Mark missing contracts and unknown costs.
4. Top-Down Surface Forcing Gaps
   Trace each action to its engine path. Identify missing links and unmeasured budgets.
5. Candidate Load-Bearing Vertical Slice (Wave 0)
   Propose one real path through every layer. State its witness, exclusions and future sockets.
```

### Pre-Production Technical Spike Runner (Mode 1.5)

```text
##subagent-quiet-clause
STRICT LOCK: READ-ONLY ON CANONICAL REPO <REPO_PATH> @ <SHA>
Read spikes/<SPIKE-ID>/BRIEF.md and <allowed inputs>. Confirm the disk and isolation boundary.
Run only inside the out-of-repo <campaign-workspace>/spikes/<SPIKE-ID>/work/ directory.
Keep build outputs there. Set GOWORK=off if a parent go.work exists.
Exercise the real API or workload within <cap>. Do not simulate elapsed time or infer success.
Capture commands, environment, exits and raw measurements. Compare with the predeclared threshold.
Write spikes/<SPIKE-ID>/RECEIPT.md using the receipt fields above; use BLOCKED-ENV for missing tools.
Report any product bet at risk. Leave probe and evidence intact for independent verification.
```

### Domain Sub-Plan Architect (Mode 2)

```text
##subagent-quiet-clause
STRICT LOCK: READ-ONLY ON CANONICAL REPO <REPO_PATH> @ <SHA>
Read <contract, Spine, seam matrix, design, relevant scouts and spike results>.
Write only plan/domains/<DOMAIN>-PLAN.md. Apply the Anti-Template Law: no sibling tables or copied Spine prose.
Start from domain physics: actual APIs, resource bounds, failure modes, strict readers and evidence.
Bind imports and exports by SEAM-MATRIX Seam ID. Request missing seams; never invent local equivalents.
For each blueprint give CAPABILITY-ID, outcome, dependencies, wave, size (S|M|L) and observable proof.
Separate the real W0 subset from W1..Wn extensions. Show how later variants fit without replacement.
Flag unresolved constraints and fallback joints. Do not write wave entries.
```

### Dual-Plan & Seam Skeptic — Stage F0-Carbon (Mode 2)

```text
##subagent-quiet-clause
STRICT LOCK: READ-ONLY ON CANONICAL REPO <REPO_PATH> @ <SHA>
Read <all Mode 2 artifacts, approved bets, uncertainty ledger and spike evidence> independently.
Write only plan/research/DUAL-PLAN-SKEPTIC.md. Try to falsify each claim on these axes:
- potemkin-slice: Can the surface pass without the real engine?
- slice-bloat: Which feature can wait without weakening the proof?
- corner-paint: Which later variant forces a rewrite of the first contract?
- seam-clash: Where do producer and consumer disagree about shape, timing or failure?
- orphan-engine: Which primitive has no upstream caller or payoff?
- budget-bust: Which aggregate path exceeds a surface limit?
- domain-blindspot: Which domain-specific failure escaped its plan?
- unspiked-risk: Which high-impact assumption lacks a valid measurement?

- [ ] DPS-NNN | <sev> | <axis> | <locator> | <failure proof> | <fix>

Verified Sound Seams
- <Seam ID> | <producer and consumer locators> | <checks and supporting evidence>
```

## Carbon mega-program traps (41-50)

- 41. Pairwise audit explosion: scout by domain, then synthesize across all returns to catch multi-way failures.
- 42. Template cloning: derive each plan from its own runtime constraints; move common structure to the Spine.
- 43. Paper certainty: measure high-blast assumptions before freezing interfaces around them.
- 44. Disposable slice: replace canned responses with real first-version contracts and engine calls.
- 45. Horizontal sprawl: cut extra backends and screens, not layers of the proof.
- 46. Closed types: reserve the next variant's extension point even when only one variant ships.
- 47. Orphan engine: trace every shared primitive to a user or workflow outcome.
- 48. Bottom-up budgeting: allocate surface limits before optimizing individual queries.
- 49. Probe contamination: keep experiments outside the checkout and recheck clean status after each run.
- 50. Decision overload: rank forks by tier and defer detailed entries until their wave unlocks.
