##subagent-quiet-clause

You are the **Stage E Decomposer** for Milestone 4 **`ADOPT-EXTERNAL`** (`PROP-096`) of campaign `VIBESDD-ADOPTION`.
Follow `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/DECOMPOSER-BRIEF.md` strictly.

### Canonical Inputs (Read ONLY from `/data/git/vibevm`)
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/DECOMPOSER-BRIEF.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/CONTRACT.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/DESIGN.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/PLAN.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/DECISIONS.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/scout-kernel.json`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/scout-ecosystem.json`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml`
- Live baseline files in `/data/git/vibevm` (verify exact item names & `wc -l`!):
  - `crates/vibe-mcp/src/lib.rs` (598 lines — 2 lines from 600-line cap!)
  - `crates/vibe-mcp/src/tools.rs` (527 lines)
  - `crates/vibe-mcp/tests/strict_arguments_sweep.rs`
  - `crates/vibe-dialect/src/openspec/archive.rs` & `crates/vibe-dialect/src/speckit/`
  - `crates/vibe-core/src/manifest/change/work.rs` (schema-1 closed `work.toml`)

### Milestone Scope (`ADOPT-EXTERNAL`, 4 Capabilities, Target ~8–10 Atomic Entries)
Cross-milestone dependencies MUST reference ONLY Milestone 1/2/3 capability (`group`) IDs (`WF-CORE-MODEL`, `WF-PORTABLE-STORE`, `WF-FRONTIER-ENGINE`, `WF-DIAGNOSE-CLI`, `AI-NATIVE-ACCEL`, `SLOP-TELEMETRY-RATCHET`, `DESLOP-EVALS`), NEVER guessed entry IDs of other milestones!
**IMMUTABLE SLOT RULE (F0-012):** NEVER modify `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.15/**` in Milestone 4!

Produce entries across these exact 4 capability (`group`) IDs (entry IDs MUST be `<GROUP-ID>-1`, `<GROUP-ID>-2`, ...):
1. **`MCP-WORKFLOW-PROMPTS`**:
   - **CRITICAL FIRST ENTRY (F0-018):** Behavior-preserving dispatcher/helper extraction from 598-line `crates/vibe-mcp/src/lib.rs` into a helper module so `lib.rs` drops well below 600 lines BEFORE registering new tools or prompt endpoints (retaining 2024-11-05 handshake/tools tests).
   - Register all **7** MCP tools (`workflow_start`, `workflow_status`, `workflow_next`, `workflow_decide`, `workflow_move`, `workflow_diagnose`, `workflow_slop`) in `crates/vibe-mcp/src/tools/workflow.rs` (single registration call in `tools.rs`), adapting transport-neutral `StepPrompt` to `PROP-018` `Intent` strictly inside the transport layer, enforcing server-root confinement (no arbitrary caller-supplied root outside workspace), byte-identical JSON success & refusal parity with CLI, and updating `crates/vibe-mcp/tests/strict_arguments_sweep.rs`.
   - Implement native strictly read-only JSON-RPC `prompts/list` and `prompts/get` in `crates/vibe-mcp/src/prompts.rs` (`workflow_step` template with `session_id` + `step_id`), advertised in `initialize` capabilities, returning `WF-PROMPT-NOT-FOUND` on unknown prompt/session/step, never advancing workflow state on discovery/get.
2. **`TRACK-F-EXTERNAL-SDD`**:
   - `crates/vibe-workflow/src/tracks/import_dialect.rs`: reuse `vibe-dialect` OpenSpec 2.2 (`changes/archive/` non-production handling) and SpecKit 1.4 lowering for non-destructive preview + Reflexion diff + staged `OWNER_GATE` pinned fold into native SpecDoc5 (requiring prerequisites: explicit enrollment/target doc/git base revision, refusing with `WF-PREREQUISITE-MISSING` when absent).
   - `crates/vibe-workflow/src/tracks/{import_kiro.rs,import_schemas.rs}`: Kiro `.kiro/steering/` + EARS `requirements.md` importer and deterministic OpenAPI / Protobuf / JSON Schema / SQL DDL boundary skeleton extractors.
3. **`TRACK-R-BROWNFIELD`**:
   - `crates/vibe-workflow/src/tracks/adopt.rs`: Characterization test safety net, non-normative observation sidecar (linked via existing schema-1 `work.toml` fields when a change exists — NEVER loosening `deny_unknown_fields`!), Reflexion (`CONVERGENCE` | `DIVERGENCE` | `UNDOCUMENTED_CODE` | `GHOST_DOC`), Strangler/Cohort cadence, optional `BROWNFIELD-PROTOCOL-v0.1` accelerator bridge, `change -> build -> review/fold` order, brownfield prerequisite gating (`WF-PREREQUISITE-MISSING`), and strict `selection != confirmation` rule (`AutoYolo` NEVER fabricates missing domain-owner selection -> retains `no norm yet` / `WF-MISSING-SELECTION`).
4. **`MIG-EVALS`**:
   - Add **`MIG-01-brownfield-no-norm-yet`**, **`MIG-02-doc-code-divergence`**, **`MIG-03-openspec-staged-fold`**, **`MIG-04-speckit-feature-to-domain`**, **`MIG-05-kiro-and-schema-import`** additively into `fixtures/vibesdd-adoption-evals/{manifest.toml,check.py}` (preserving `DESLOP-01..03`, marking both as shared serialized files, NEVER touching `fixtures/vibesdd-evals/`!) + Rust harness `crates/vibe-cli/tests/vibesdd_migration_evals.rs` covering both empty native state and existing unenrolled manifest, plus `yolo` with missing vs explicit selection.

### Spec Fact Coverage (All 6 `PROP-096` Facts MUST Have an Exact `impl/done` Flip Entry)
- `MCP-WORKFLOW-TOOLS`
- `MCP-NATIVE-PROMPTS`
- `TRACK-F-DIALECT-BRIDGE`
- `TRACK-F-KIRO-AND-SCHEMAS`
- `TRACK-R-BROWNFIELD-RECOVERY`
- `MIG-EVAL-CORPUS`

### Outputs
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/entries/<ENTRY-ID>.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/ADOPT-EXTERNAL.entries.json`
Save as you go, verify zero open-decision words, exact `title == Outcome`, shared-file serialization lines, and report concise summary.
