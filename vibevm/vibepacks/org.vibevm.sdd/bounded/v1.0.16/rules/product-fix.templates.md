# Live audit records

Copy each section into its named file under the [campaign](product-fix.md). Replace placeholders. Keep `registry/` at root; put captures, reviews, handoff and PMI under the active cycle. Evidence paths start at campaign root.

## GROUP-STATE.toml

```toml
schema_version = 1
group_id = "<slug>"
active_cycle = 1
contract_rev = 1
[routing]
hub_member = "lead"
driver = "<approved transport>"
[locks]
STAND_LOCK = "free"
BUILD_LOCK = "free"
CAPTURE_LOCK = "free"
[[members]]
id = "lead"
role = "surface-owner"
[[repos]]
name = "shop"
path = "<absolute checkout>"
dialect = "<dialect>"
```

## cycles/cycle-001/CYCLE-STATE.toml

```toml
cycle_id = "cycle-001"
campaign_entry = "new"
audit_scope = "full"
parent_closed_cycle = ""
phase = "inventory"
contract_rev = 1
contract_sha256 = "<digest>"
[denominator]
total_atomic_surfaces = 1
[[repos]]
id = "shop"
branch = "<branch>"
sha = "<revision>"
pin = "frozen no-change"
planned_case_ids = ["buy", "cold", "denied", "retry"]
```

## audit/BASELINE.md

Record the exact working DB/stand harness command and schema fingerprint in Mode 1. Recheck both before reusing a helper in delivery Mode 3.

## registry/ — one file per heading

```toml
# targets.toml
[[targets]]
id = "public"
rule_ids = ["no-staff-tools"]

# Optional preset fields:
distribution_knobs = { allow_guest_checkout = true }
build_flags = ["include_cart"]

# roles.toml
[[roles]]
id = "buyer"
goal = "Order one item"

# surfaces.toml
[[surfaces]]
id = "cart"
kind = "surface"
repo = "shop"
owner_member = "lead"
route = "/cart"
targets = ["public"]
roles_visible = ["buyer"]
code_globs = ["src/cart/**"]
last_audited_sha = ""
last_audited_cycle = 0

# journeys.toml
[[journeys]]
id = "order"
surfaces = ["cart"]
happy = "buy"
unhappy = ["cold", "denied", "retry"]

# dependencies.toml
[[dependencies]]
id = "submit"
from = "cart"
to = "orders"
expected_visible_transition = "Receipt appears"
expected_effect = "One order"
forbidden_effect = "Duplicate order"
oracle_ref = "<order count probe>"

# debt-ledger.toml
[[items]]
id = "D-001"
status = "open"
found_in_cycle = 1
owner_member = "lead"
cluster = "checkout"
needs_owner_policy_choice = false
evidence_pngs = ["cycles/cycle-001/captures/r/blind/b.png"]
evidence_reviews = ["cycles/cycle-001/reviews/r.md"]
```

Append `[[events]]` with `debt_id`, `cycle_id`, `status`, reason and evidence for each transition; latest event wins. Keep original items intact. For `verified-fixed`, record a positive `closed_in_cycle` no earlier than discovery and link distinct initial and closure reviews and PNGs. For build-process debt only (`paired_regression_guards` entry starting `CI / release build:`), pair discovery capture `driver-report.md` with a campaign `*-report.md` citing the debt ID and closure capture with a private technical witness containing `binary_sha256`. Keep both cycles’ PNGs.

## captures/r/blind/manifest.json

When `before_png != after_png`, require nonempty `action_neutral` describing only the input. Run `blind --require-actions` for new packets. No `visible_summary`, technical verdicts or private paths. Hash final bytes outside the file.

```json
{
  "version": 1, "opaque_id": "r", "role_goal": "Order one item",
  "steps": [{"n": 1, "before_png": "a.png", "action_neutral": "Click Buy", "action": {"kind": "click", "visible_label_or_xy": "Buy"}, "after_png": "b.png", "first_feedback_ms": 80, "settled_ms": 950}],
  "files": [{"id": "a.png", "sha256": "<digest>"}, {"id": "b.png", "sha256": "<digest>"}]
}
```

## Blind Critic prompt

> Review only the staged blind inputs provided. Never use shell commands to inspect or read files. No repository access. The only CLI exception is the orchestrator-required terminal completion signal (e.g. `worker-done`) once at the very end to submit your report, without file reads or command substitution.

## handoff/checkout/BRIEF.md

```md
Goal: D-001 — preserve one order through retry.
Evidence: <review and frame>. Owner: lead. Boundary: submit.
Non-Goals: no new payment provider. Policy choices: none.
Contradiction check: <Non-Goal → WHEN/THEN → compatible or hold>.
```

## handoff/checkout/SCENARIOS.md

```md
The checkout MUST prevent duplicate orders on retry.
#### Scenario: D-001 retry
- GIVEN a submitted order with a lost response
- WHEN the buyer retries
- THEN one receipt appears and the order count remains one
```

## handoff/checkout/TARGET-REPOS.toml

```toml
# Seed scope: check adjacent layers before freezing the roster.
cluster_id = "checkout"
debt_ids = ["D-001"]
surface_ids = ["cart"]
dependency_ids = ["submit"]
recommended_workflow = "<dialect route>"
[[repos]]
name = "shop"
path = "<absolute checkout>"
baseline_sha = "<revision>"
code_globs = ["src/cart/**"]
```

## pmi/pmi-registry.toml

```toml
[[cases]]
id = "retry"
pack = "Acceptance/QA"
journey = "order"
debt_ids = ["D-001"]
steps = ["Submit", "Interrupt response", "Retry"]
expected = "One order and receipt"
[[cases]]
id = "buy"
pack = "Demo/Presale"
journey = "order"
debt_ids = []
steps = ["Submit"]
expected = "Receipt"
```

## telemetry/<campaign>.md

```md
## Entry <number> · <date> · <wave and phase>
Packet/debt: <ID>. Worked: <evidence>. Friction: <observed rework>.
Proposed check: <owner and action>. Next-cycle result: <witness>.
```

## Eight common product-audit traps

1. Stale embedded web bundle: hash served bytes before scoring.
2. Green selector without real effect: check an independent oracle.
3. Leaked summary in manifest: reject and isolate a new reviewer.
4. Unmasked temp paths: inspect pixels as well as text. In isolated temporary desktop overlays, copy (never symlink) the main executable if config resolves relative to `realpath(execPath)`.
5. Cartesian PMI explosion: select cases by risk and audience.
6. Buried retry attempts: reconcile sequence numbers against the run log.
7. Unverified target globs: require a file hit per pattern, not per repo.
8. Overstated screenshot sample: report inspected and available counts separately.
