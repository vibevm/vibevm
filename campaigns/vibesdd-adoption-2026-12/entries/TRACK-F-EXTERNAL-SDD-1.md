# TRACK-F-EXTERNAL-SDD-1

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** A selected OpenSpec or SpecKit domain produces a read-only Reflexion preview that separates live candidates, historical provenance and unresolved mappings.

**Write.** `crates/vibe-workflow/src/tracks/mod.rs`, `crates/vibe-workflow/src/tracks/import_dialect.rs`, `crates/vibe-workflow/src/diagnose.rs`, `crates/vibe-workflow/tests/import_dialect_preview.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workflow --test import_dialect_preview dialect_preview_preserves_bytes_and_history -- --exact`

**Depends on.** WF-CORE-MODEL, WF-DIAGNOSE-CLI, HOST-WAVE1-BRIDGE

**Read first.** `crates/vibe-dialect/src/registry.rs` (recipe, area); `crates/vibe-dialect/src/recipe.rs` (LoweringRecipe, Lowered, UnitOrigin, SourceTree); `crates/vibe-dialect/src/openspec/archive.rs` (archived_changes); `crates/vibe-dialect/src/speckit/mod.rs` (SpecKit14, AREA); `crates/vibe-dialect/tests/openspec_archive.rs` (SESSION, SHORTEN); `crates/vibe-dialect/tests/speckit_requirements.rs` (SPEC); `crates/vibe-workflow/src/diagnose.rs` (consumer domain report); `vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml` (TRACK-F-DIALECT-BRIDGE).

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-DIALECT-BRIDGE.

**Decisions already made.**
- Add `pub mod import_dialect;` to tracks/mod.rs unless that exact line is already there. In import_dialect.rs define `pub fn preview_dialect(root: &Path, domain: &Path, dialect: &str, edition: &str) -> Result<ImportPreview, WorkflowErrorCode>`; use the prerequisite workflow error type, not a transport error. `ImportPreview { candidates, diagnostics }`: each candidate carries `source_path`, `locator`, `target`, `title`, `body`, `origin_space`, `evidence_for`, `evidence_against`, `mapping`; sort by `(source_path,locator,target)`, diagnostics by `(source_path,locator,code)`. `mapping` is `proposed`, `historical` or `unresolved`; only `proposed` is selectable. Unavailable evidence is `unknown`, never green. `target` is nullable until the native domain document address is supplied. Include this preview under `import_preview` on the existing per-domain diagnosis row for L4a/b, without starting a session. F-2 alone wires the frontier; no new CLI verb.
- Baseline `wc -l`: vibe-workflow and its tests are absent (0); shared prerequisite modules are created before execution. Keep each Rust file within 600 lines and this atom within 500 authored lines. Use `specmark::scope!` + `#[spec(implements = URI)]` with the full fact URI, no domain `unwrap`/`expect`, doctests on public crate-root items, `cargo fmt`, `cargo clippy -- -D warnings`, zero new conform findings. Lead regenerates `specmap.json`.

**Tests and steps.**
1. Read only regular files in the selected directory through the held consumer-root grant using the registered area. Supply project bytes (domain-relative forward-slash paths) to `recipe("openspec","2.2")` or `recipe("speckit","1.4")` then `lower(&SourceTree { files })`. For OpenSpec the domain is the `openspec` directory; for SpecKit it contains `specs` and `.specify`. No Markdown parser, rendered tree writer, network or patch backend.
2. Join each lowered unit ID and inclusive `start_line`/`end_line` to its owning document source, preserving the section content and relative source in locator `path:Lstart-Lend`. Keep changes, questions, diagnostics and archive provenance. Closed rows and void units are historical only; open-change rows remain proposals, completed SpecKit task boxes are inventory, never run evidence. Mark *every* ambiguous/colliding mapping unresolved; a source-backed answer or contradiction needs an actual revision-bound witness, not text similarity. Keep both sides in a Reflexion diff: join evidence only by target address and exact input, render both witness references and expected/observed output, then report `CONVERGENCE` for an evidenced match, `DIVERGENCE` for an evidenced contradiction, otherwise `unknown`. A disagreement is never resolved by prioritizing the document.
3. In `dialect_preview_preserves_bytes_and_history`, take the exact SESSION/SHORTEN bytes from the named archive test under the first two paths below and the minimal SpecKit feature below. Hash all fixture files, include a title-only native document, run twice in reversed discovery order; assert stable candidates, exact source lines and proposed text, archived rows never selectable, unchanged external/native bytes, no generated native docs. Map two live rows to one native address and assert both unresolved. Add `specs/003-export/tasks.md` containing `- [x] T001 Write export`; there is still no observed test run.
```text
openspec/specs/session/spec.md
openspec/changes/archive/2026-11-30-shorten-idle-timeout/specs/session/spec.md
```
```markdown
# Feature Specification: Export
## Requirements
### Functional Requirements
- **FR-001**: System MUST export a report as CSV.
```

4. Source of mappings and witnesses: under the held root consume optional `<domain>/observations/import.json` (outside the recipe file set), strict schema 1: `document` = canonical native document URI, `mappings` = rows `{source_path,locator,source_id,origin_space,target,input,expected_output}`, `witnesses` = rows `{target,input,subject_revision,exit_code,stdout_path,stdout_sha256}`. Paths project-relative; locator must match the actual lowerer origin, target a fragment of document, source text/digest taken from actual bytes. Rows declare proposed mappings only, never selection authority. No input file: retain source rows with null target/unknown evidence; no witness or no verifiable Git base: unknown. Join by exact target and input, require successful run at actual HEAD and digest of held stdout; compare expected UTF-8 output to actual stdout with one final LF removed (no trim). Preserve raw bytes/refs. Bind preview hash to source bytes, candidate, revision and destination. Test two distinct live paths mapped to one fragment (both unresolved), then separate targets with matching, contradictory and missing consumed witness files; tamper bytes and refuse the prior classification. Include `.specify/memory/constitution.md` with an addressable protocol norm, not merely a detection marker. For each candidate expose proposed PROP-043 `status`, canonical `requires` and optional `audience`, `action`/`actionstage`, `ref`; include them in the preview digest without changing selectability. Use `progress-core` to validate the proposed metadata. Assert OpenSpec and SpecKit functional promises such as FR-001 have `status="spec/done" requires="implementation,verification"`, while constitutional/protocol norms have `status="spec/done" requires="specification"` and decision norms `requires="decision"`, with their applicable audience. Test exact fields and source locators, not just class labels; absent code edges do not prevent a self-carried norm from resolving terminal at `spec/done`.

**Not in this entry.** Enrollment, native staging, Kiro/schema parsing, external writeback or fact completion.

Entries that write crates/vibe-workflow/src/tracks/mod.rs run one after another.
Entries that write crates/vibe-workflow/src/tracks/import_dialect.rs run one after another.
Entries that write crates/vibe-workflow/src/diagnose.rs run one after another.
Entries that write crates/vibe-workflow/tests/import_dialect_preview.rs run one after another.
