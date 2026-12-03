##subagent-quiet-clause

You are the **Stage G Entry Reviser** for Milestone 4 **`ADOPT-EXTERNAL`** (`PROP-096`) of campaign `VIBESDD-ADOPTION`.
Follow `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/REVISER-BRIEF.md` strictly.

### Canonical Inputs (Read ONLY from `/data/git/vibevm` — NEVER your own worktree!)
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/REVISER-BRIEF.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/DESIGN.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/PLAN.md`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/DECISIONS.md`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml`
- `/data/git/vibevm/vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/ADOPT-EXTERNAL.entries.json`
- `/data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/ADOPT-EXTERNAL.skeptic.md`
- Live baseline files in `/data/git/vibevm` to verify EVERY skeptic claim before fixing or rejecting! Do NOT read `PROP-055`.

### Broadcast Stage H Lead Decisions to Apply (See `DECISIONS.md`)
1. **Cross-milestone `PROP-093` completion flips owned by M4 (NO `done-too-early`!):**
   - `PROP-093#WF-CRATE-LAYERING` and `PROP-093#WF-CLI-SURFACE` were intentionally left `spec/done` in M1 until M4 wires `vibe-mcp` onto `vibe-workflow`, proves all 7 CLI/MCP verbs (`start|status|next|decide|move|diagnose|slop`) in parity, and exposes read-only native MCP prompts.
   - Add exact `Status: WF-CRATE-LAYERING becomes impl/done in this entry` and `Status: WF-CLI-SURFACE becomes impl/done in this entry` (with `vibevm/vibespecs/common/PROP-093-workflow-driver-and-control-levels.xml` + a unique host `ZERO-BYPASS` change directory `vibevm/vibespecs/changes/adopt-<entry-id-lowercase>/**` in `Write` and `#[specmark::spec(verifies = ...)]` edges!) onto the FINAL completing `MCP-WORKFLOW-PROMPTS` entry (after both 7-tool parity AND native `prompts/list`/`prompts/get` pass!).
2. **Shared canonical envelope encoder & `ring` Ed25519 verifier in `vibe-workflow`:** Both `vibe-cli` and `vibe-mcp` call the shared canonical JSON envelope encoder and `ring = "0.17"` Ed25519 `TrustStore` verifier in `crates/vibe-workflow` (zero `vibe-mcp -> vibe-cli` cycle, zero external `gpgv` or `/etc`!).
3. **Shared `fixtures/vibesdd-adoption-evals/` schema (M3 + M4 aligned 100%):**
   - `manifest.toml` uses `schema = 1` with additive `[[cases]]` tables (`id`, `track = "deslop" | "mig"`, `dir`), zero hardcoded count (reconciling the M3/M4 manifest disagreement!).
   - Trusted Rust harness (`crates/vibe-cli/tests/vibesdd_migration_evals.rs`) executes the `vibe` binary in disposable copies and writes structured evidence into `RUN_DIR` (NEVER executing fixture-supplied scripts like `orders/service.py` inside Python!).
   - `python3 -I fixtures/vibesdd-adoption-evals/check.py <CASE_ID> <RUN_DIR>` is a pure evidence-only grader (+ `--verify-manifest` across mixed DESLOP+MIG cases!).
4. **Host `ZERO-BYPASS` change directories:** Every M4 completing entry that folds a host `PROP-096` or `PROP-093` status flip reserves its own unique bounded `vibevm/vibespecs/changes/adopt-<entry-id-lowercase>/**` in `Write` (both `.md` and `.entries.json`).
5. **Cross-milestone dependencies & unsupported-track test migration:**
   - Add `HOST-WAVE1-BRIDGE` to `depends_on` of `TRACK-F-EXTERNAL-SDD-1` and `TRACK-R-BROWNFIELD-1` (producer of `tracks/mod.rs`).
   - Use `WorkflowErrorCode` / typed refusal consistently (never undefined `WorkflowError`).
   - Authorize and serialize the prior M1 unsupported-track test files when activating `Import` (in F-2) and `Adopt` (in R-2), migrating ONLY the activated track and rerunning the wrapper checks.
6. **Splitting oversized entries (`too-big`):** Split `MCP-WORKFLOW-PROMPTS-2` (read-only vs mutating families + shared `vibe-safefs::Project` held-root confinement + `strict_arguments_sweep` chained check) and `TRACK-F-EXTERNAL-SDD-3` (Kiro EARS vs JSON/YAML OpenAPI & JSON Schema vs Protobuf/SQL DDL) cleanly into bounded <= 500 authored-line entries using next free numbers in their groups, keeping each `impl/done` flip strictly on the final proving entry!
7. **Immutable boundaries:** NEVER touch `vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.15/**` or `fixtures/vibesdd-evals/**`.
8. **Apply Evidence Quorum on ALL 32 findings** in `ADOPT-EXTERNAL.skeptic.md`: every `- [ ]` MUST become `- [x] fixed: ...` or `- [x] rejected: <reason + exact verified path::item>`. Fix every real bug (`dispatcher.rs` serialization line, `lib.rs` 300–406 count, exact CLI snake_case wire table `--session`, `Idle_timeout` casing, `.specify/memory/constitution.md` for L4b in MIG-04, explicit selection/promotion CLI input protocol, non-clobbering digest-named sidecar, committed target OID + pre-apply drift check, `strict_arguments_sweep` chaining).

### Validation Before Finishing
Run `python3 /data/git/vibevm/campaigns/vibesdd-adoption-2026-12/research/validate_plan.py` and confirm ZERO M4 errors/warnings, all 6 `PROP-096` + 2 deferred `PROP-093` (`WF-CRATE-LAYERING`, `WF-CLI-SURFACE`) facts flipped cleanly, zero open `- [ ]` items in `ADOPT-EXTERNAL.skeptic.md`, and clean DAG. Report concise summary!
