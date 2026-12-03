# PLAN — `VIBESDD-ADOPTION` Campaign

**Root Campaign Node:** `VIBESDD-ADOPTION` (under `VIBEVM-ROADMAP`, order `27`, mandate `OWNER-VIBESDD-ADOPTION-20261203`)  
**Baseline:** `/data/git/vibevm` @ `04a7a88ee48c460d3547cbfea075ed0f06b4e653`

---

## Milestone Summary & Wave Alignment

| Order | Milestone (`phase` ID) | Wave | Normative Spec | Expected Entries | Core Deliverable |
|---:|---|---|---|---:|---|
| 10 | `ADOPT-WORKFLOW` | Wave 1 | `PROP-093` | 9–11 | Pure `vibe-workflow` crate, portable `private <-> shared` state, 3-level `ControlLevel` (`strict` / `yolo-arch-guard` [default] / `yolo`), digest-bound `OWNER_GATE`, consumer-aware `diagnose`, CLI-first `vibe workflow` |
| 20 | `ADOPT-HOST-NEON` | Wave 1 | `PROP-094` | 7–9 | `working-rules@1.0.14` (Process Neon v1.4 on-demand + `1.0.12` fix), `vibesdd@1.0.15` (6th skill `vibe-workflow-driver` + CLI bootstrap), optional `org.vibevm.ai-native/*` Stack Accelerator seam, `/data/git/vibevm` Wave 1 mixed-version bridge + 1 real host change slice |
| 30 | `ADOPT-ANTISLOP` | Wave 2 | `PROP-095` | 9–11 | Observational Anti-Slop telemetry (`vibesdd-inspect` + `rust-ai-native` accelerator), `auto_control` mode + `tools/vibe-slop-check.sh`, `Track D` (`DCE` + `DSE` + `DTE` + 7 dispositions + Cold Skeptic + Antigravity/Claude profile + behavioral counterexample gate + tombstone/`heir` fold), compositional `Track U`, `DESLOP-01..03` evals |
| 40 | `ADOPT-EXTERNAL` | Wave 3 | `PROP-096` | 8–10 | `vibe-mcp` `workflow_*` tools + native MCP `prompts/list`/`prompts/get`, `Track F` (`vibe-dialect` OpenSpec 2.2 / SpecKit 1.4 preview + staged fold + Kiro EARS + schema skeleton extractors), `Track R` (Characterization + Reflexion + Strangler + `BROWNFIELD-PROTOCOL` bridge), `MIG-01..05` evals |

*(Total estimated campaign size: ~33–41 atomic entries across 4 milestones / 16 capabilities — tight, high-leverage, zero bloat!)*

---

## Capability Breakdown (Strictly Disjoint `phase` / `group` / `entry` IDs)

### Milestone 1: `ADOPT-WORKFLOW` (Wave 1 Core — `PROP-093`)
| Capability (`group` ID) | Size | Core Outcome | Owner |
|---|---:|---|---|
| `WF-CORE-MODEL` | M | Workspace-registered `vibe-workflow` crate with closed types, `ControlLevel`, `GateClass`, `AutoControlMode`, `WorkflowErrorCode`, and zero Cargo cycles | `crates/vibe-workflow` |
| `WF-PORTABLE-STORE` | M | Publishable-by-construction portable state (`workflow.toml`, `candidates.toml`, `subject_revision` evidence) with safe `private <-> shared` `move` and secret/escape preflight | `crates/vibe-workflow` |
| `WF-FRONTIER-ENGINE` | M | Idempotent step issuance/replay (`step_id`), atomic CAS advance, post-change frontier derived from `process_status` + typed `change review` + observed tests, bounded `REPAIR` halt, digest-bound `OWNER_GATE` | `crates/vibe-workflow` |
| `WF-DIAGNOSE-CLI` | M | Consumer-root & per-domain `diagnose` (`L0..L7`, observational signals, `unknown`) and CLI-first `vibe workflow start|status|next|decide|move|diagnose` | `crates/vibe-workflow`, `crates/vibe-cli` |

### Milestone 2: `ADOPT-HOST-NEON` (Wave 1 Host & Packages — `PROP-094`)
| Capability (`group` ID) | Size | Core Outcome | Owner |
|---|---:|---|---|
| `NEON-WORKING-RULES` | M | `org.vibevm.world/working-rules@1.0.14` with Process Neon v1.4 on-demand role cards, steward `blocked` state mapping, zero unconditional boot bloat, and fixed `1.0.14` boot paths (resolving `1.0.12` bug) | `vibevm/vibepacks/org.vibevm.world/working-rules/v1.0.14` |
| `VIBESDD-1015-PACK` | M | Complete sealed `org.vibevm.world/vibesdd@1.0.15` (`min_vibe_version = "1.0.14"`, keeping `1.0.14` immutable + pinning legacy `trial_vibesdd`/`vibesdd_lesson` fixture resolution to `=1.0.14`) shipping 6th skill `vibe-workflow-driver`, all track recipes, Antigravity/Claude Anti-Slop profile, and CLI bootstrap for Cursor/Antigravity/Claude Desktop | `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.15`, `crates/vibe-cli/tests/trial_vibesdd/support.rs` |
| `AI-NATIVE-ACCEL` | M | Optional `org.vibevm.ai-native/*` Stack Accelerator seam detecting installed `rust-ai-native`/`typescript-ai-native`/`go-ai-native` and exposing `health`/`conform`/`tripwire`/`fast-loop`/`codemod`/`tcg`/`BROWNFIELD-PROTOCOL` hooks | `crates/vibe-workflow` |
| `HOST-WAVE1-BRIDGE` | M | General `Track V` (`tracks/bridge.rs`) workflow engine + mixed-version Wave 1 enrollment of `/data/git/vibevm` into `vibesdd@1.0.15` + `working-rules@1.0.14` with `[project].process = "vibesdd"` and end-to-end host dogfood test (real section + inline-fact preflight change slice, `private <-> shared` move, 3 control levels, zero-bypass) | `crates/vibe-workflow`, `/data/git/vibevm/vibe.toml`, `crates/vibe-cli/tests` |

### Milestone 3: `ADOPT-ANTISLOP` (Wave 2 Anti-Slop & Release Upgrade — `PROP-095`)
| Capability (`group` ID) | Size | Core Outcome | Owner |
|---|---:|---|---|
| `SLOP-TELEMETRY-RATCHET` | M | Observational `DCE`/`DSE`/`DTE` & 7-smell telemetry extending `vibesdd-inspect` (plus `rust-ai-native` accelerator feed), `auto_control = advisory|enforce-ratchet`, and ready automation script `tools/vibe-slop-check.sh` | `crates/vibe-workflow`, `tools/` |
| `SLOP-TRACK-D-ENGINE` | L | Bounded-cohort `Track D` (`deslop`) workflow: 7 dispositions (`defer-unchanged`), **DCE + DSE + DTE** passes, diff-triggered Cold Skeptic packet (consuming the sealed M2 Antigravity/Claude profile), mandatory behavioral counterexample witness, `Retext` / tombstone+`heir` + local `#[spec]`/`scope!` edge migration | `crates/vibe-workflow` |
| `TRACK-U-UPGRADE` | M | Compositional `Track U` (`upgrade`) planner orchestrating `vibe update`, `PROP-044` per-file manifest migrations, `PROP-051` explicit conversions, idempotent `vibe skill install`, and semantic `workflow` steps | `crates/vibe-workflow` |
| `DESLOP-EVALS` | M | Separate versioned offline eval suite `fixtures/vibesdd-adoption-evals/` (`DESLOP-01..03`: spec distillation + DSE, code DCE + control preservation, DTE mock-mirror replacement) | `fixtures/vibesdd-adoption-evals/`, `crates/vibe-cli/tests` |

### Milestone 4: `ADOPT-EXTERNAL` (Wave 3 MCP & External Migrations — `PROP-096`)
| Capability (`group` ID) | Size | Core Outcome | Owner |
|---|---:|---|---|
| `MCP-WORKFLOW-PROMPTS` | M | `vibe-mcp` `workflow_*` tools (`InlineBackend`, CLI parity) and native read-only JSON-RPC `prompts/list` & `prompts/get` in `crates/vibe-mcp/src/prompts.rs` | `crates/vibe-mcp` |
| `TRACK-F-EXTERNAL-SDD` | L | `Track F` (`import`) reusing `vibe-dialect` OpenSpec 2.2 (`changes/archive/`) & SpecKit 1.4 lowering for Reflexion preview + staged pinned fold, plus Kiro `.kiro/` EARS importer and OpenAPI/Protobuf/JSON Schema/SQL DDL skeleton extractors | `crates/vibe-workflow` |
| `TRACK-R-BROWNFIELD` | L | `Track R` (`adopt`) brownfield workflow: Characterization net, non-normative observation sidecar, Reflexion (`CONVERGENCE/DIVERGENCE/UNDOCUMENTED_CODE/GHOST_DOC`), Strangler/Cohort cadence, optional `BROWNFIELD-PROTOCOL-v0.1` bridge, `change->build->review/fold` | `crates/vibe-workflow` |
| `MIG-EVALS` | M | Separate versioned offline eval cases `MIG-01..05` verifying `no norm yet` on suspected bugs, `DIVERGENCE` pause, OpenSpec/SpecKit staged fold, and Kiro/schema import | `fixtures/vibesdd-adoption-evals/`, `crates/vibe-cli/tests` |

---

## Lead-Only Steps (Never Executor Entries)
1. Regenerating `/data/git/vibevm/specmap.json` after each milestone / campaign closeout.
2. Verifying byte-identical mirror parity of `CLAUDE.md`, `AGENTS.md`, `GEMINI.md` after `vibe install` during Wave 1 host enrollment.
3. Running `git push` or publishing packages to external registries (requires explicit owner authorization).
4. Inserting Mode 2 entries into `~/.vibe/steward/contexts/.../plan.toml` and refreshing `GOAL.md` & `view/index.html`.
