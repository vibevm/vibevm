# DESIGN — `VIBESDD-ADOPTION` Campaign

**Authority order:** Normative specs (`PROP-093..096` + locked `PROP-018/044/051/071/080/081/084/087/088/089/090/091/092`) > `DESIGN.md` > `PLAN.md` > `entries/*.md`.

---

## 1. Closed Vocabulary & Data Enums (Zero Collisions with Plan States)

Never use `plan.toml` states (`blocked`, `deferred`, `accepted`, `done`, `active`, `planned`) as workflow step/gate data tokens.

### 1.1 Control Level (`ControlLevel` — wire/CLI/config/future GUI dropdown)
Closed 3-value enum (`serde(rename_all = "kebab-case")`):
- `strict` — every `OwnerGate` (both `routine` and `architectural`) pauses and requires explicit human confirmation bound to candidate SHA-256.
- `yolo-arch-guard` (**DEFAULT**) — `routine` gates auto-proceed with recorded `ApprovalProvenance::AutoRoutine`; `architectural` gates pause and require explicit human confirmation.
- `yolo` — all gates (`routine` and `architectural`) auto-proceed without user prompt, recording `ApprovalProvenance::AutoYolo` in the audit trail (never falsifying `HumanConfirmed`).

CLI flag: `--control-level <strict|yolo-arch-guard|yolo>` (alias `--control`). Project default config file: dedicated tracked **`vibevm/workflow.toml`** (`schema = 1`, `deny_unknown_fields`, outside `vibevm/vibespecs/` so `vibe-facts` never scans it and outside `.vibe/` so Git tracks it): keys `schema`, `control_level` (default `"yolo-arch-guard"`), `allow_yolo_override` (default `true`), `auto_control` (default `"advisory"`), `ratchet_baseline` (default `"vibevm/slop-ratchet.json"`). Precedence: CLI flag (subject to `allow_yolo_override`) > session override > `vibevm/workflow.toml` > built-in defaults.

### 1.2 Gate Class (`GateClass`)
- `routine`: non-contract / mechanical / reversible steps (e.g., running diagnostics, refreshing non-conflicting characterization tests, prose `Retext` without semantic change, staging non-normative observations, mechanical `vibe update` within constraints).
- `architectural`: load-bearing product/contract/irreversible decisions (new or retired `spec://` promises, domain boundary choices, `MERGE_DUPLICATE`/`RETIRE_ZOMBIE`/`DEMOTE_TO_DESIGN`, destructive DCE/DSE/DTE deletions, `DIVERGENCE` doc-vs-code resolution, host `ZERO-BYPASS` enrollment, Product Freeze, shared publication confirmation).

### 1.3 Auto-Control Telemetry Mode (`AutoControlMode` — D-7)
Closed 2-value enum (`serde(rename_all = "kebab-case")`):
- `advisory` (**DEFAULT**) — `vibe workflow slop` and `vibe workflow diagnose` always exit `0` on valid scans and emit measured observations, denominators, and `unknown` without blocking (`PROP-087`/`PROP-089`).
- `enforce-ratchet` — opt-in automated enforcement mode (used by CI and `tools/vibe-slop-check.sh` invoking `vibe workflow slop --auto-control enforce-ratchet`): compares current mechanical metrics against a tracked versioned baseline file (default `vibevm/slop-ratchet.json` or `--baseline <path>`) and exits non-zero ONLY when configured mechanical ceilings regress without an explicit reviewed exception entry. Semantic labels remain advisory even here.

### 1.4 Workflow Step Outcome (`StepOutcome` — never reuses plan states)
- `issue-prompt` — returns replayable `StepPrompt` with stable `step_id` and expected predecessor (CLI exit `0`).
- `repair-needed` — gate predicate failed; returns targeted repair prompt + `failure_fingerprint`; stops cleanly with `halted-repeat` if identical fingerprint repeats or retry budget (`max_retries`, default `3`) expires (CLI exit `0` on structured JSON report; refusal verbs exit non-zero).
- `awaiting-owner` — `OWNER_GATE` pause returned by `next` / `status` (CLI exit `0` + `DECISION-SHEET.md` view + exact `effect_manifest_sha256` list requiring `vibe workflow decide`). By contrast, calling `decide` without valid confirmation or calling `next --ack` past an unconfirmed architectural gate returns non-zero with `WF-APPROVAL-REQUIRED` and zero state mutation!
- `halted-repeat` — stopped cleanly on repeated identical failure or exhausted retries with minimal missing input and resume command.
- `completed` — workflow session finished its declared evidence predicates (explicitly distinct from human product acceptance!).

### 1.5 Portable Storage Placement (`StorageKind`) & Atomic Integrity
- `private` — untracked local directory (default `<project>/.vibe/workflows/<session_id>/`), verified untracked/ignored (refuses pre-tracked destination unless explicit `--storage shared`).
- `shared` — repository-tracked directory **outside `vibevm/vibespecs/`** (default `<project>/vibevm/workflows/<session_id>/`), NEVER scanned by `vibe-facts`/`specmap`, portable across machines.
- `custom` — explicit user-provided path; classified by Git exposure (if tracked, obeys full `shared` publishability rules).
- **Publishability on ALL writes:** every write into `shared` or tracked `custom` (including initial `start --storage shared` and post-`move` writes) runs symlink/escape/secret preflight.
- **Canonical Effect Manifest & Detached Receipt:** every destructive/publication approval hashes an immutable `effect_manifest.json` (paths, before/after content digests, selected tests, witness & Skeptic digests, destination) into `effect_manifest_sha256`, and stores the approval/provenance in a detached `receipt.json` (zero self-referential hashing!).
- **Idempotency & Atomic Commit:** each session maintains `commit.json` (monotonic generation + `last_request_sha256` + `last_response`). Identical retry replays `last_response`; distinct request with stale predecessor fails with `WF-STALE-PREDECESSOR`; `move` uses staged no-follow copy + atomic swap with zero partial dual-authority split.
- **Trust Boundary & `yolo` Selection Rule:** `vibe workflow decide` requires `--confirm-digest <effect_manifest_sha256>` + `--actor human` (refused if `VIBE_AGENT_RELAY=1` without matching out-of-band digest; `allow_yolo_override = false` in `vibevm/workflow.toml` refuses CLI `--control-level yolo`). On import, copied receipts are verified against `effect_manifest.json` and current HEAD; stale/unverified receipts pause in `awaiting-owner`. Under `yolo`, `AutoYolo` skips confirmation prompts ONLY — it NEVER fabricates a missing domain-owner selection (`no norm yet` / `WF-MISSING-SELECTION`).

### 1.6 Workflow Track (`WorkflowTrack`)
- `bridge` (`Track V` — Legacy VibeVM `L5 -> L7`)
- `upgrade` (`Track U` — Compositional release upgrade `L6 -> L7`)
- `deslop` (`Track D` — Semantic Distillation + `DCE` / `DSE` / `DTE`, orthogonal to `L`-level)
- `import` (`Track F` — External SDD `OpenSpec` / `SpecKit` / `Kiro` + schemas)
- `adopt` (`Track R` — Brownfield reverse-engineering `L0–L3 -> L7`)

### 1.7 Anti-Slop Dispositions (`CandidateDisposition` — 7 closed values)
1. `essential-contract` (prefer `Retext` on same URI for prose cleanup)
2. `merge-duplicate` (requires `heir_uri` -> `spec/void` tombstone + explicit local edge migration)
3. `demote-to-design` (move implementation detail out of normative baseline)
4. `retire-zombie` (`DSE` — unreachable/obsolete norm -> `spec/void` tombstone)
5. `tautology-drop` (`DSE` — unfalsifiable vacuous noise -> `spec/void` if published, else remove)
6. `drift-conflict` (spec != code != test -> `architectural` `OWNER_GATE`)
7. `defer-unchanged` (mixed or insufficiently evidenced unit -> untouched, never forced)

### 1.8 Track D Optimization Passes (`OptimizationPass`) & Spec-Smell Signals (`SpecSmellKind`)
- `OptimizationPass`:
  - `dce` — Dead Code Elimination (unreachable items, dead pass-through wrappers, speculative indirection, clone consolidation)
  - `dse` — Dead Spec Elimination (zero-consumer zombie specs, superseded duplicates via `heir`, vacuous tautologies, orphaned stale drafts)
  - `dte` — Dead Test Elimination (hollow mock-mirror tests failing behavioral counterexample/mutation probes, orphan zombie tests for void/removed behavior, redundant clone tests, unjustified permanently ignored tests)
- `SpecSmellKind` (`serde(rename_all = "kebab-case")`): `implementation-leakage`, `tautology-fluff`, `norm-duplication`, `zombie-spec`, `context-obesity`, `rubber-stamp-edge`, `hollow-verification`.
- `DESLOP` corpus case IDs (`fixtures/vibesdd-adoption-evals/`): `DESLOP-01-spec-distillation-and-dse`, `DESLOP-02-code-dce-with-control`, `DESLOP-03-dte-mock-mirror-replacement`.
- `MIG` corpus case IDs (`fixtures/vibesdd-adoption-evals/`): `MIG-01-brownfield-no-norm-yet`, `MIG-02-doc-code-divergence`, `MIG-03-openspec-staged-fold`, `MIG-04-speckit-feature-to-domain`, `MIG-05-kiro-and-schema-import`.

### 1.9 Closed Refusal / Diagnostic Error Codes (`WorkflowErrorCode`)
- `WF-SESSION-NOT-FOUND`
- `WF-INVALID-STATE`
- `WF-STALE-PREDECESSOR`
- `WF-STALE-APPROVAL` (candidate SHA-256 or target base revision drifted)
- `WF-APPROVAL-REQUIRED` (control level requires human confirmation; silent agent self-approval refused in `strict` / `architectural` under `yolo-arch-guard`)
- `WF-UNSAFE-PATH` (absolute path, `..`, symlink, or escape during portable move/export)
- `WF-SECRET-DETECTED` (potential secret/private marker blocked during `move --to shared`)
- `WF-CONCURRENT-ADVANCE` (atomic lock/revision CAS mismatch)
- `WF-WRITE-AREA-VIOLATION` (unexpected edits outside step write area)
- `WF-REPEAT-HALT` (identical repair fingerprint repeated / retry cap reached)
- `WF-SKEPTIC-REQUIRED` (destructive Track D action lacks independent cold Skeptic or explicit human review)
- `WF-BEHAVIORAL-WITNESS-MISSING` (destructive DCE/DSE/DTE lacks passing behavioral counterexample witness)
- `WF-RATCHET-REGRESSION` (`auto_control = enforce-ratchet` mechanical ceiling exceeded without reviewed exception)
- `WF-UNSUPPORTED-TRACK` (requested track not yet implemented by the running binary version)
- `WF-PREREQUISITE-MISSING` (missing manifest/target document/git base revision required for promotion or fold)
- `WF-MISSING-SELECTION` (no affirmative domain-owner selection supplied — even under `yolo`, never fabricated)
- `WF-PROMPT-NOT-FOUND` (MCP `prompts/get` unknown prompt name, session ID, or step ID)

### 1.10 Deterministic `diagnose` Level Evidence Table (Consumer-Root & Per-Domain)
Evaluated strictly against the **selected consumer manifest/lock** (never recursively scanning published packages under `vibepacks/`):
- `L7`: consumer manifest requires current `vibesdd` (`>=1.0.15`), selects `[project].process = "vibesdd"`, lock current, zero unresolved host specmap errors.
- `L6`: consumer manifest requires older `vibesdd` (`1.0.14`) or stale lock/skills behind current release.
- `L5`: consumer manifest `vibe.toml` present without `vibesdd` dependency (`vibevm/vibespecs/` present).
- `L4a/b/c`: no native `vibe.toml` (or mounted dialect) with `openspec/` (`L4a`), `.specify/` + `specs/` (`L4b`), or `.kiro/specs/` (`L4c`).
- `L3`: agent rules (`CLAUDE.md`/`AGENTS.md`/`.cursor/rules/*`/`.github/copilot-instructions.md`) without `L4`–`L7`.
- `L2`: informal specs (`docs/rfc*`, `*.feature`, PRD/ADR specs) without `L3`–`L7`.
- `L1`: prose docs (`README*`/`docs/`) and/or machine schemas (`*.openapi.*`/`*.proto`/`*.graphql`/`*.sql`/`*.schema.json`) without `L2`–`L7`.
- `L0b` / `L0a`: source code with detected test suite (`L0b`) or without (`L0a`).
- Hybrid/monorepo repos report **per-domain** level rows plus `mixed: true` and `unknown` where evidence is insufficient (never collapsing a mixed repo to one misleading highest level).

### 1.11 Canonical `PROP-043` Fact-Syntax & Reversing/Migration `requires` Assignment Table
Every fact emitted, reversed, upgraded, distilled, or folded across all five tracks (`Track V`, `Track U`, `Track D`, `Track F`, `Track R`) MUST pass `progress-core` (`FactStatus::parse`, `ArtifactRequirements::parse_csv` in canonical `ArtifactKind` declaration order: `specification`, `implementation`, `verification`, `documentation`, `decision`, `research`, `plan`, `disposition`, `external`; `resolve_terminal`) before staging or fold:
- **Never emit bare `unclassified` migrated facts** (every newly reversed/migrated live fact carries explicit canonical `requires`).
- **Never attach `requires` to `*/void` tombstones** (`PROP-043#REQUIRES-ABSENCE`: strip `requires` whenever setting `status="spec/void"`).
- **Never silently drop `requires`, `audience`, `action`, `actionstage`, or `ref` during folds** (`PROP-043#TERMINAL-FOLD-LAW`).
- **Deterministic source-to-metadata mapping:**
  - Code-backed behavioral promises (`Track R` `CONVERGENCE`/selected `UNDOCUMENTED_CODE`, `Track F` OpenSpec/SpecKit functional requirements, Kiro EARS behavioral clauses) -> `status="spec/done"` at staging (advancing to `impl/done`/`test/done` only after real `implements`/`verifies` edges and green witnesses) + `requires="implementation,verification"`.
  - Self-carried non-code norms (architectural decisions, ADRs, conventions, constitution/protocol text, promoted Kiro steering, plans, research, dispositions) -> `status="spec/done"` + `requires="decision" | "specification" | "plan" | "research" | "disposition"` (closing honestly as `terminal` without code!) + `audience="agent"|"user"|"author"|"dev"` where applicable.
  - Documentation-only norms -> `status="doc/done"` (self-carried) or `spec/done` + `requires="documentation"` + `audience`.
  - Machine schema boundaries (OpenAPI/Protobuf/JSON Schema/SQL DDL) -> `status="spec/done"` + owner-selected `requires="specification,implementation,verification"`, `requires="specification,external"` (with non-empty `ref="..."`), or `requires="specification"`.
  - Retired/voided claims (`GHOST_DOC` / resolved `DIVERGENCE` / `Track D` `retire-zombie` / `merge-duplicate` / `tautology-drop`) -> `status="spec/void"` with NO `requires` attribute (and `heir` when merged).
  - `Track D` `demote-to-design` -> either retires the code fact (`spec/void` without `requires`) or switches `requires` honestly to `"decision"`/`"specification"`.

---

## 2. Crate Architecture & Cargo Dependency DAG (Zero Cycles!)

Verified baseline DAG (`scout-kernel.json`):
`vibe-cli -> {vibe-mcp, vibe-trace, vibe-requirements, vibe-workspace, vibe-check, vibe-dialect, vibe-facts, vibe-core}`  
`vibe-mcp -> {vibe-trace, vibe-requirements, vibe-workspace, ...}`  
`vibe-trace -> {vibe-requirements, vibe-workspace, ...}`  
`vibe-requirements -> {vibe-workspace, vibe-dialect, vibe-facts, vibe-core}`

**New library crate: `crates/vibe-workflow`** (registered in root `Cargo.toml` `[workspace.members]`, `[workspace.default-members]`, `[workspace.dependencies]`, and `conform.toml` `[rust] gated`):
- **Depends ONLY on lower crates:** `progress-core` (standalone PROP-043 parser/terminality crate, zero `vibe-*` deps), `vibe-core`, `vibe-safefs`, `vibe-facts`, `vibe-specdoc`, `vibe-dialect`, `vibe-workspace`, `vibe-requirements`, `vibe-trace`, `vibe-check`, `vibe-publish` (for `compat` types), `specmark` (toolchain macro — distinct from runtime consumer `org.vibevm.ai-native/*` stack detection!), plus workspace standard crates (`serde`, `toml`, `serde_json`, `sha2`, `ring`, `thiserror`, `anyhow`).
- **NEVER depends on `vibe-mcp` or `vibe-cli`!**
- **Returns transport-neutral `StepPrompt { session_id, step_id, predecessor_step_id, title, body, read_files, write_area, expected_evidence, gate_class }`:**
  - In Wave 1, `crates/vibe-cli/src/commands/workflow/` exposes ALL 7 subcommands (`vibe workflow start|status|next|decide|move|diagnose|slop`) under ONE `Command::Workflow(WorkflowArgs)` variant, keeping `command.rs` and `main.rs` safely under 600 lines.
  - In Wave 3, `crates/vibe-mcp/src/tools/workflow.rs` + `crates/vibe-mcp/src/prompts.rs` adapt the EXACT same `vibe-workflow` crate into all 7 MCP tools (`workflow_start`, `workflow_status`, `workflow_next`, `workflow_decide`, `workflow_move`, `workflow_diagnose`, `workflow_slop`, updating `strict_arguments_sweep.rs` and extracting dispatcher helper from 598-line `vibe-mcp/src/lib.rs` first!) AND native read-only MCP Prompts (`prompts/list`, `prompts/get`).

---

## 3. Exact Code Layout Table (Shared-File & 600-Line Budget Discipline)

Current baseline line counts near 600-line `conform.toml` cap:
- `crates/vibe-cli/src/cli/command.rs` (`510` lines) -> add ONLY 1 enum variant (`Workflow(WorkflowArgs)`) + thin sub-module `crates/vibe-cli/src/cli/workflow.rs`!
- `crates/vibe-cli/src/main.rs` (`572` lines) -> add ONLY 1 match arm delegating to `commands::workflow::run(...)`!
- `crates/vibe-cli/src/command_progress.rs` (`525` lines) -> add ONLY 1 compact policy row!
- `crates/vibe-mcp/src/lib.rs` (`598` lines — **2 lines from cap!**) -> extract prompt dispatch into `crates/vibe-mcp/src/prompts.rs` (and trim/split helper if adding >1 line to `lib.rs`!).
- `crates/vibe-mcp/src/tools.rs` (`527` lines) -> register new tools via a sibling module `crates/vibe-mcp/src/tools/workflow.rs` (1 registration call in `default_tools`).

| Component / Concern | Exact Canonical File Path(s) | Owner Milestone |
|---|---|---|
| Core workflow model, control levels, state store, portable move/export | `crates/vibe-workflow/src/{lib.rs,model.rs,control.rs,state.rs,portable.rs,error.rs}` | `ADOPT-WORKFLOW` |
| Step frontier derivation (`process_status` + `change review` + evidence + retries) | `crates/vibe-workflow/src/{frontier.rs,gates.rs,prompt.rs,decision.rs}` | `ADOPT-WORKFLOW` |
| Repo/domain diagnosis (`L0..L7`, `H` signals, consumer-root aware, never recursive publish confusion) | `crates/vibe-workflow/src/diagnose.rs` | `ADOPT-WORKFLOW` |
| CLI adapter (`vibe workflow start/status/next/decide/move/diagnose/slop`) | `crates/vibe-cli/src/cli/workflow.rs`, `crates/vibe-cli/src/commands/workflow/{mod.rs,render.rs,decide.rs,slop.rs}` | `ADOPT-WORKFLOW` (6 verbs) + `ADOPT-ANTISLOP` (`slop` subcommand) |
| Optional AI-Native Stack Accelerator (`rust-ai-native`, `typescript-ai-native`, `go-ai-native`) | `crates/vibe-workflow/src/accelerator/{mod.rs,ai_native.rs}` | `ADOPT-HOST-NEON` |
| Process Neon v1.4 on-demand role pages + stale `1.0.12` boot fix | `vibevm/vibepacks/org.vibevm.world/working-rules/v1.0.14/**` | `ADOPT-HOST-NEON` |
| Complete sealed `vibesdd@1.0.15` (6th skill `vibe-workflow-driver`, all track recipes, Antigravity/Claude Anti-Slop profile, CLI bootstrap for Cursor/Antigravity) | `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.15/**` | `ADOPT-HOST-NEON` |
| Host Wave 1 mixed-version bridge & pilot change | `crates/vibe-workflow/src/tracks/bridge.rs`, `/data/git/vibevm/vibe.toml`, `crates/vibe-cli/tests/...` | `ADOPT-HOST-NEON` |
| Anti-Slop telemetry (`DCE` + `DSE` + `DTE` signals, cohort snapshot, auto-control ratchet) | `crates/vibe-workflow/src/slop/{mod.rs,spec_smells.rs,code_signals.rs,test_signals.rs,ratchet.rs}` | `ADOPT-ANTISLOP` |
| Track D workflow recipe (`deslop-semantic`), Cold Skeptic packet, behavioral witness gate, tombstone/edge planner | `crates/vibe-workflow/src/tracks/deslop.rs`, `tools/vibe-slop-check.sh` | `ADOPT-ANTISLOP` |
| Compositional Track U release upgrade planner (`vibe update` + `PROP-044` + `PROP-051` + `skill install`) | `crates/vibe-workflow/src/tracks/upgrade.rs` | `ADOPT-ANTISLOP` |
| Anti-Slop offline eval corpus (`DESLOP-01..03`, separate from `PROP-092` 12-case corpus) | `fixtures/vibesdd-adoption-evals/{manifest.toml,check.py,DESLOP-*}`, `crates/vibe-cli/tests/vibesdd_deslop_evals.rs` | `ADOPT-ANTISLOP` |
| Wave 3 MCP tools + native MCP Prompts (`prompts/list`, `prompts/get`) | `crates/vibe-mcp/src/prompts.rs`, `crates/vibe-mcp/src/tools/workflow.rs`, `crates/vibe-mcp/tests/mcp_workflow_prompts.rs` | `ADOPT-EXTERNAL` |
| Track F External SDD (`vibe-dialect` OpenSpec 2.2 / SpecKit 1.4 preview + staged fold, Kiro EARS, OpenAPI/Proto/SQL schema skeleton) | `crates/vibe-workflow/src/tracks/{import_dialect.rs,import_kiro.rs,import_schemas.rs}` | `ADOPT-EXTERNAL` |
| Track R Brownfield Reverse-Engineering (Characterization + Reflexion + Strangler + `BROWNFIELD-PROTOCOL` bridge) | `crates/vibe-workflow/src/tracks/adopt.rs` | `ADOPT-EXTERNAL` |
| Migration offline eval corpus (`MIG-01..05`, separate from `PROP-092`) | `fixtures/vibesdd-adoption-evals/MIG-*`, `crates/vibe-cli/tests/vibesdd_migration_evals.rs` | `ADOPT-EXTERNAL` |

---

## 4. Normative Specifications (`PROP-093`..`PROP-096`)

All four specs live in `/data/git/vibevm/vibevm/vibespecs/common/` (`status="spec/done"` until completing entry flips to `impl/done`). Existing `PROP-091` (`vibesdd@1.0.14`) and `PROP-092` (12-case eval corpus) remain untouched and green!

1. **`PROP-093-workflow-driver-and-control-levels.xml`** (owned by `ADOPT-WORKFLOW`):
   - `WF-CRATE-LAYERING` (pure `vibe-workflow` below CLI & MCP, zero Cargo cycles, `StepPrompt` separate from `PROP-018` delivery mailbox)
   - `WF-PORTABLE-STATE` (publishable-by-construction `workflow.toml` + `candidates.toml` + relative evidence with `subject_revision`, strictly separate from `steward/plan.toml` and schema-1 `work.toml`; honest `move` private<->shared)
   - `WF-IDEMPOTENT-FRONTIER` (session ID, step ID, idempotent replay on lost stdout, atomic CAS persistence, post-change frontier derived from `process_status` + typed `change review` rows + observed tests, bounded `REPAIR` halt)
   - `WF-CONTROL-LEVELS` (closed 3-level `strict` | `yolo-arch-guard` [default] | `yolo` switch in CLI/config/spec, `GateClass` `routine` vs `architectural`, honest provenance `HumanConfirmed` / `AutoRoutine` / `AutoYolo`)
   - `WF-DIGEST-APPROVAL` (`OWNER_GATE` bound to `candidate_sha256` + `base_revision` + `step_id`, merge-drift invalidation, out-of-band human confirmation when required)
   - `WF-CONSUMER-DIAGNOSE` (consumer-root & per-domain `L0..L7` + observational signals + `unknown`, distinguishing published vs installed vs selected)
   - `WF-CLI-SURFACE` (`vibe workflow start|status|next|decide|move|diagnose|slop`, read-only `status`, CLI-first parity contract, frozen exit-code/refusal mapping)
2. **`PROP-094-host-adoption-neon-and-accelerators.xml`** (owned by `ADOPT-HOST-NEON`):
   - `NEON-WORKING-RULES-1014` (`working-rules@1.0.14` canonical on-demand Process Neon v1.4 Mode 1 Audit / Product Freeze / Mode 2 delta, fixing stale `1.0.12` boot paths, zero unconditional boot bloat, steward leaf state translation `blocked`, local transport neutrality)
   - `VIBESDD-1015-SURFACE` (`org.vibevm.world/vibesdd@1.0.15` keeping `1.0.14` immutable, `min_vibe_version = "1.0.14"`, 6 skills adding `vibe-workflow-driver`, workflow recipes, CLI-bootstrap fallback for Cursor/Antigravity/Claude Desktop)
   - `STACK-ACCELERATOR-SEAM` (optional `org.vibevm.ai-native/*` capability detector for `rust-ai-native` / `typescript-ai-native` / `go-ai-native`, consuming `health`, `conform`, `deviation_debt`, `tripwire`, `fast-loop`, `codemod`, `tcg`, `BROWNFIELD-PROTOCOL-v0.1` with zero hard core dependency)
   - `HOST-BRIDGE-MIXED` (Wave 1 mixed-version enrollment of `/data/git/vibevm` into `vibesdd@1.0.15` + `working-rules@1.0.14` with `[project].process = "vibesdd"`, zero rewrite of untouched historical `PROP-*`, `ZERO-BYPASS` on future baseline edits, verified on 1 real host change slice)
3. **`PROP-095-antislop-distillation-and-upgrade.xml`** (owned by `ADOPT-ANTISLOP`):
   - `SLOP-OBSERVATIONAL-TELEMETRY` (observational signals extending `vibesdd-inspect` for 7 spec-smell classes + code/test slop proxies + `rust-ai-native` accelerator data, explicit denominators & `unknown`, zero kernel verdicts)
   - `SLOP-AUTO-CONTROL` (`auto_control = advisory | enforce-ratchet` mode + ready automation script `tools/vibe-slop-check.sh`, mechanical ratchet against versioned baseline with reviewed exceptions)
   - `SLOP-TRINITY-DCE-DSE-DTE` (bounded cohort semantic distillation with 7 dispositions including `defer-unchanged`, explicitly covering **DCE** Dead Code Elimination, **DSE** Dead Spec Elimination, and **DTE** Dead Test Elimination)
   - `SLOP-COLD-SKEPTIC` (diff-impact triggered independent review covering `merge-duplicate`, `retire-zombie`, `demote-to-design`, `tautology-drop`, DCE, DTE; standalone context-free packet; satisfied by fresh independent agent OR explicit human owner review; optional Antigravity-lead -> Claude Code worker profile)
   - `SLOP-BEHAVIORAL-WITNESS-AND-FOLD` (mandatory passing behavioral counterexample witness BEFORE destructive deletion; `Retext` preferred for prose cleanup; `spec/void` + `heir` + explicit local `#[spec]`/`scope!` migration; separate spec-fold and code/test-cleanup diffs; cold-reader byte/accuracy measurement)
   - `TRACK-U-COMPOSITIONAL-UPGRADE` (compositional release upgrade planner combining `vibe update`, `PROP-044` guarded per-file manifest migrations, `PROP-051` explicit conversion, idempotent `vibe skill install`, and semantic `workflow` steps without inferring `epoch` from product semver)
   - `DESLOP-EVAL-CORPUS` (separate versioned offline eval suite `fixtures/vibesdd-adoption-evals/` covering `DESLOP-01..03`, hotspot + unflagged control, never mutating `PROP-092`'s 12 cases)
4. **`PROP-096-mcp-prompts-and-external-migration.xml`** (owned by `ADOPT-EXTERNAL`):
   - `MCP-WORKFLOW-TOOLS` (`workflow_start`, `workflow_status`, `workflow_next`, `workflow_decide`, `workflow_move`, `workflow_diagnose`, `workflow_slop` in `vibe-mcp` delegating directly to `vibe-workflow` via `InlineBackend`, byte-identical JSON semantics with CLI, updating `strict_arguments_sweep.rs`)
   - `MCP-NATIVE-PROMPTS` (JSON-RPC `prompts/list` and `prompts/get` in `vibe-mcp/src/prompts.rs`, advertised in `initialize` capabilities, strictly read-only over active step prompts — never advancing workflow state on discovery/get)
   - `TRACK-F-DIALECT-BRIDGE` (reusing `vibe-dialect` OpenSpec 2.2 `changes/archive/` and SpecKit 1.4 lowering for non-destructive preview + Reflexion diff + staged `OWNER_GATE` pinned fold into native SpecDoc5)
   - `TRACK-F-KIRO-AND-SCHEMAS` (Kiro `.kiro/steering/` + EARS `requirements.md` importer and deterministic OpenAPI/Protobuf/JSON Schema/SQL DDL boundary skeleton extractor)
   - `TRACK-R-BROWNFIELD-RECOVERY` (Characterization safety net + non-normative observation sidecar + Reflexion `CONVERGENCE/DIVERGENCE/UNDOCUMENTED_CODE/GHOST_DOC` + Strangler/Cohort cadence + optional `BROWNFIELD-PROTOCOL-v0.1` bridge -> `change -> build -> review/fold` order)
   - `MIG-EVAL-CORPUS` (separate versioned offline eval cases `MIG-01..05` verifying `no norm yet` on suspected bugs, `DIVERGENCE` pause, OpenSpec/SpecKit staged fold, and Kiro/schema import)

---

## 5. Rules Every Mode 2 Entry Must Respect
1. `Planned at commit 04a7a88ee48c460d3547cbfea075ed0f06b4e653`.
2. Target `<= 500` changed authored lines per entry (machine-sealed eval fixture evidence excluded when explicitly noted), `<= 600` physical lines per Rust file (`conform.toml`).
3. Every check uses `bash tools/cargo-test-ran.sh ...` naming NEW test(s) that fail before work and pass after (and `TERM=xterm-256color` whenever invoking `vibesdd_lesson` / `vibe doc check --examples`).
4. Every gated Rust crate obeys `conform.toml`: zero `.unwrap()`/`.expect()` in domain code, `specmark::scope!`, `#[spec(implements = ...)]`, `thiserror` messages citing `spec://...`, doctests on public items in `src/lib.rs`, `cargo fmt`, `cargo clippy -D warnings`.
5. Shared files (`Cargo.toml`, `conform.toml`, `command.rs`, `main.rs`, `command_progress.rs`, `lib.rs`, `tools.rs`, `strict_arguments_sweep.rs`, `vibe.toml`, `fixtures/vibesdd-adoption-evals/manifest.toml`, `fixtures/vibesdd-adoption-evals/check.py`) MUST end with `"Entries that write <file> run one after another."`, use conditional manifest additions, and contain zero hard-coded totals.
6. Lead owns `specmap.json` regeneration and `CLAUDE.md`/`AGENTS.md`/`GEMINI.md` mirror verification.
7. Zero open-decision words (`decide`, `choose`, `consider`, `if appropriate`, `as needed`, `TBD`, `"..."` inside fenced literal blocks).
8. All phase, group, and entry IDs MUST be **pairwise disjoint** (`len(all_ids) == len(set(all_ids))`) and disjoint from all existing nodes in `plan.toml`!
9. **Immutable sealed `vibesdd@1.0.15` slot (F0-012):** ALL files of `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.15/` (including all 6 skills, workflow recipes, and `references/antigravity-claude-antislop.md`) are sealed completely in Milestone 2 BEFORE Wave 1 lock enrollment; Wave 2/3 entries NEVER modify `vibesdd/v1.0.15/` bytes!
10. **Fold target kind discipline (F0-006 / F0-026):** Native fold operates on addressable sections (never inline `<FACT fact="true">` paragraphs directly); inline-fact edits operate via pinned enclosing section preserving sibling IDs; parent `remove` expands the cohort to every live descendant before approval.
11. **Zero new conform findings (F0-025):** Gated crates satisfy 0 new conform findings (preserving baseline 146 ambient / 0 new).
