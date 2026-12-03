##subagent-quiet-clause

You are a **Stage F0 Spec Reconciler** for the `VIBESDD-ADOPTION` campaign on `/data/git/vibevm`.
Read ONLY from the canonical repository `/data/git/vibevm` (NEVER from your own worktree checkout). Do NOT edit any Rust code, existing locked PROPs (`PROP-091`, `PROP-092`), fixtures, or `specmap.json`.

### Your Owned Files (Edit ONLY these 2 files)
1. `/data/git/vibevm/vibevm/vibespecs/common/PROP-095-antislop-distillation-and-upgrade.xml`
2. `/data/git/vibevm/vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml`

### Required Inputs to Read First (from `/data/git/vibevm`)
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/DESIGN.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/DECISIONS.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/SYSTEM-SKEPTIC.md`
- Both owned XML files above.

### Mandatory Stage F0 Reconciliations to Apply
Keep all existing fact IDs (`SLOP-OBSERVATIONAL-TELEMETRY`, `SLOP-AUTO-CONTROL`, `SLOP-TRINITY-DCE-DSE-DTE`, `SLOP-COLD-SKEPTIC`, `SLOP-BEHAVIORAL-WITNESS-AND-FOLD`, `TRACK-U-COMPOSITIONAL-UPGRADE`, `DESLOP-EVAL-CORPUS` in `PROP-095`; `MCP-WORKFLOW-TOOLS`, `MCP-NATIVE-PROMPTS`, `TRACK-F-DIALECT-BRIDGE`, `TRACK-F-KIRO-AND-SCHEMAS`, `TRACK-R-BROWNFIELD-RECOVERY`, `MIG-EVAL-CORPUS` in `PROP-096`) intact, unique, and `status="spec/done"`. Preserve clean SpecDoc5 XML and human-only attribution.

#### In `PROP-095-antislop-distillation-and-upgrade.xml`:
1. **F0-017 (Fix 4 slugged URIs):** Replace all slugged document IDs (`common/PROP-087-...`, `common/PROP-089-...`, `common/PROP-044-...`) with their canonical short specmap document IDs (`common/PROP-087`, `common/PROP-089`, `common/PROP-044`), preserving the `#anchor` suffixes! Check every `spec://` URI in `PROP-095` against canonical short IDs.
2. **F0-002, F0-003, F0-004 (CLI verb & tracked ratchet baseline):** Name the exact CLI command `vibe workflow slop` (with `--auto-control advisory|enforce-ratchet` and `--baseline <path>`), name the tracked versioned default baseline **`vibevm/slop-ratchet.json`** (NOT inside gitignored `.vibe/`!), name the tracked config file **`vibevm/workflow.toml`**, and specify that `tools/vibe-slop-check.sh` invokes `vibe workflow slop --auto-control enforce-ratchet` validating against a reviewed baseline (never letting a candidate silently raise its own ceiling or self-insert exceptions; missing baseline returns `WF-PREREQUISITE-MISSING`, never misreported as regression).
3. **F0-006, F0-009, F0-015, F0-023, F0-026 (Fold target kind, cohort expansion, independent witness channel, compat oracle):**
   - Distinguish addressable sections vs inline `<FACT fact="true">` paragraphs (inline-fact edits via pinned enclosing section preserving sibling IDs; `fold-would-reformat` never silently rewrites historical files).
   - **F0-026 (Cohort expansion on parent `remove`):** Before classification or approval, expand the proposed effect set from actual fold and cleanup diffs; removing a parent section tombstones ALL live descendants, so EVERY disappearing descendant/verifier MUST be added to the reviewed cohort with its own disposition, per-obligation successor/witness or explicit retirement (else defer unchanged), under every `ControlLevel` including `yolo`!
   - **F0-009 & F0-015 (Effect manifest & pre-fold witness channel):** Bind both spec-fold and cleanup diffs, selected tests, and Skeptic/witness artifacts into canonical `effect_manifest.json` + detached `receipt.json`; run positive/negative counterexample probes in disposable isolated copies and record them as **independently checked workflow witness records** keyed to exact candidate bytes (explicitly separate from `PROP-087` `change review --against ... --with-coverage`, which has no evidence input and stays untouched; kernel `verified-observed` applies only to eligible clean current runs with explicit coverage evidence).
   - **F0-023 (`registry check-compat` availability):** Select an explicit eligible release pair when available; distinguish unavailable/refused on project-only or first-version hosts from completed-breaking comparisons, report unknown external consumers honestly, and run local edge/anchor inventory independently.
4. **F0-012 (Immutable `vibesdd@1.0.15`):** State that Wave 2 consumes the Antigravity-lead -> Claude Code worker Anti-Slop profile already sealed in `vibesdd@1.0.15` during Wave 1 (never mutating the already-enrolled `1.0.15` coordinate).
5. **F0-016 & F0-020 (`convert-source` & Track U end-to-end eval coverage):** In `TRACK-U-COMPOSITIONAL-UPGRADE`, specify `convert-source <explicit paths>` for bounded per-file conversion (reserving `convert-spec-src` strictly for a separately approved whole-tree inventory), inspect IR/byte-loss classification before write, and include Track U interruption/partial-replay/refusal verification alongside `DESLOP-01..03`.

#### In `PROP-096-mcp-prompts-and-external-migration.xml`:
1. **F0-018 & F0-027 (All 7 MCP tools, `lib.rs` 600-line extraction, `InlineBackend` transport adaptation, error contract):**
   - Expose ALL **7** MCP tools (`workflow_start`, `workflow_status`, `workflow_next`, `workflow_decide`, `workflow_move`, `workflow_diagnose`, `workflow_slop`), updating `strict_arguments_sweep.rs`, enforcing server-root confinement (no arbitrary caller-supplied root outside workspace), adapting transport-neutral `StepPrompt` to `PROP-018` `Intent` strictly inside the MCP transport adapter, and scheduling helper extraction from 598-line `vibe-mcp/src/lib.rs` before registration.
   - Freeze `prompts/get` error mapping (`WF-PROMPT-NOT-FOUND` on unknown prompt name, session ID, or step ID) and JSON parity between CLI and MCP for both success and refusal envelopes.
2. **F0-010 (Brownfield prerequisites):** Keep preview and `no norm yet` usable with zero writes. Before promotion/fold, require explicit separately gated enrollment/selection (distinguishing absent vs existing unenrolled `vibe.toml`), create-only canonical empty target document via `vibe spec new` when needed, and a real local Git base revision (refusing with `WF-PREREQUISITE-MISSING` rather than silently initializing or fabricating a base). Include MIG coverage from both empty native state and existing unenrolled manifest.
3. **F0-013 (Selection ≠ confirmation & work.toml link):** Under every `ControlLevel` including `yolo`, `AutoYolo` skips confirmation prompts ONLY and NEVER fabricates a missing domain-owner selection (`DIVERGENCE`, `no norm yet`, or product choice -> `WF-MISSING-SELECTION` / retain observation sidecar). When a native change exists, link the portable observation sidecar through existing schema-1 `work.toml` fields without loosening `deny_unknown_fields`.
4. **F0-020 (Shared eval harness):** Note that `MIG-01..05` register additively in `fixtures/vibesdd-adoption-evals/{manifest.toml,check.py}` preserving `DESLOP-01..03` coverage and leaving `PROP-092`'s `fixtures/vibesdd-evals/` completely untouched.

### Validation Before Finishing
Run Python `xml.etree.ElementTree` to verify both files are well-formed XML, use the SpecDoc5 namespace, have exact unique `fact="true"` IDs (7 in `PROP-095`, 6 in `PROP-096`) all `status="spec/done"`, and confirm ZERO slugged `PROP-NNN-...` URIs remain in either file. Report concise verification results.
