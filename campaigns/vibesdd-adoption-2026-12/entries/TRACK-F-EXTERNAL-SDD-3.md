# TRACK-F-EXTERNAL-SDD-3

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Kiro steering stays context and EARS clauses retain their source identifiers and unknown text.

**Write.** `crates/vibe-workflow/src/tracks/mod.rs`, `crates/vibe-workflow/src/tracks/import_kiro.rs`, `crates/vibe-workflow/src/tracks/import_dialect.rs`, `crates/vibe-workflow/src/diagnose.rs`, `crates/vibe-workflow/tests/import_boundaries.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workflow --test import_boundaries kiro_preserves_ears_and_unknowns -- --exact`

**Depends on.** TRACK-F-EXTERNAL-SDD-2

**Read first.** `crates/vibe-workflow/src/tracks/import_dialect.rs` (ImportPreview and gated selection); `crates/vibe-workflow/src/diagnose.rs` (import_preview); `crates/vibe-workflow/src/tracks/mod.rs` (track modules); `vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml` (TRACK-F-KIRO-AND-SCHEMAS).

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-KIRO-AND-SCHEMAS.

**Decisions already made.** At baseline these modules are absent. Budget ≤500 authored lines; ≤600 per Rust file. Use full-URI specmark scope/implements/verifies edges, fmt, clippy -D warnings, zero new conform findings, doctests for public root items. No domain unwrap/expect, specmap edits, foreign writes or implicit promotion.

**Tests and steps.**
1. Read `.kiro/steering/*.md` as attributed context only and `.kiro/specs/<feature>/requirements.md` as candidates. Preserve explicit identifiers and inclusive line spans. Parse case-insensitive WHEN/WHILE/IF clauses with comma, subject and SHALL response; IF accepts THEN, ubiquitous SHALL has no invented condition. Preserve unparsed lines verbatim with `unknown` diagnosis. Fixture `.kiro/specs/orders/requirements.md` and `.kiro/steering/orders.md` (second block):
```text
REQ-1: WHEN an order is empty, the service SHALL reject it.
REQ-2: Be helpful.
```
```text
Prefer clear order messages.
```
2. Export import_kiro::preview on borrowed `(String,Vec<u8>)` slices. Reuse F-1 row order and common candidate type including source_id/condition/response. Connect diagnosis and selected import. Behavioral EARS clauses propose `status="spec/done" requires="implementation,verification"`; check the actual staged REQ-1. Steering stays context unless the domain owner explicitly selects the located norm for promotion: stage `status="spec/done"`, self-carried `requires="decision"` or `requires="specification"`, and its `audience`. Test unselected steering remains absent and the selected steering norm resolves terminal without code via `progress-core`; use F-2 validation before staging/apply. Unknown text is never promoted. Test WHEN, WHILE, IF/THEN, unconditional SHALL and malformed REQ-2, exact inclusive line locators and bytes; check reversed slice equality and a selected Kiro row on the pinned staging route. No schema readers or status flip.

**Not in this entry.** No new execution engine, remote resolution or full language compiler.

**Size budget (authored lines).** 185 reader, 80 projection/wiring, 180 tests; count tests, fixtures and host scaffold. Hard ceiling 500.

Entries that write crates/vibe-workflow/src/tracks/mod.rs run one after another.
Entries that write crates/vibe-workflow/src/tracks/import_kiro.rs run one after another.
Entries that write crates/vibe-workflow/src/tracks/import_dialect.rs run one after another.
Entries that write crates/vibe-workflow/src/diagnose.rs run one after another.
Entries that write crates/vibe-workflow/tests/import_boundaries.rs run one after another.
