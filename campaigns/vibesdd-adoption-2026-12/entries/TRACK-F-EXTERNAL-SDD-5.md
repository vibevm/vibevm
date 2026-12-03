# TRACK-F-EXTERNAL-SDD-5

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** Protobuf and SQL boundary declarations complete the deterministic four-format preview and selected pinned fold.

**Write.** `crates/vibe-workflow/src/tracks/import_schemas.rs`, `crates/vibe-workflow/src/tracks/import_proto_ddl.rs`, `crates/vibe-workflow/tests/import_boundaries.rs`, `crates/vibe-cli/tests/import_fold.rs`, `vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml`, `vibevm/vibespecs/changes/adopt-track-f-external-sdd-5/**`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workflow --test import_boundaries kiro_and_four_schemas_are_deterministic_data -- --exact && bash tools/cargo-test-ran.sh -p vibe-workflow --test import_boundaries kiro_preserves_ears_and_unknowns -- --exact && bash tools/cargo-test-ran.sh -p vibe-workflow --test import_boundaries structured_schema_declarations_are_data -- --exact && bash tools/cargo-test-ran.sh -p vibe-cli --test import_fold selected_schema_uses_pinned_fold -- --exact`

**Depends on.** TRACK-F-EXTERNAL-SDD-4

**Read first.** `crates/vibe-workflow/src/tracks/import_dialect.rs` (ImportPreview and gated selection); `crates/vibe-workflow/src/diagnose.rs` (import_preview); `crates/vibe-workflow/src/tracks/mod.rs` (track modules); `vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml` (TRACK-F-KIRO-AND-SCHEMAS).

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-KIRO-AND-SCHEMAS. Status: TRACK-F-KIRO-AND-SCHEMAS becomes impl/done in this entry.

**Decisions already made.** At baseline these modules are absent. Budget ≤500 authored lines; ≤600 per Rust file. Use full-URI specmark scope/implements/verifies edges, fmt, clippy -D warnings, zero new conform findings, doctests for public root items. No domain unwrap/expect, specmap edits, foreign writes or implicit promotion.

**Tests and steps.**
1. Extend import_schemas with a sibling token reader: skip comments outside strings, preserve quoting/escapes, balanced parentheses/braces, line positions and original spans. Parse Protobuf service/RPC (request/return) and message field names, types and positive numbers; SQL CREATE TABLE names, columns/types, in-line/table-level primary, foreign, unique, check and null constraints. Never execute a declaration. Preserve unparsed/malformed declarations or refs as source-linked unknown rather than silently dropping them.
2. Add `orders.proto` and `orders.sql` as LF-terminated lines:
```text
syntax = "proto3"; message Order { string id = 1; } service Orders { rpc Get (Order) returns (Order); }
CREATE TABLE orders (id INTEGER PRIMARY KEY, label TEXT NOT NULL);
```
Test quoted SQL comma, comment delimiters inside literals, table-level FOREIGN KEY and CHECK with nested parentheses, broken/unclosed Proto, unsupported ALTER and declaration beside malformed syntax. Assert exact original diagnostic bytes/locator, Orders.Get and Order.id #1, sorted rows by (project-relative path, declaration locator), sorted diagnostics and full byte identity over actual forward/reverse slices including F-3/F-4 fixtures. Never infer runtime evidence.
3. CLI test: select a schema declaration through F-2 signed request, inspect pinned staging, committed target OID and unchanged foreign bytes, explicitly confirm/fold under yolo, resolve only the selected mapped fragment. Assert an unrelated Kiro/SQL row is absent from native delta. Use F-4’s same owner-selected fields for OpenAPI, JSON Schema, Protobuf and SQL: `status="spec/done"` with `requires="specification,implementation,verification"`, `requires="specification,external"` plus non-empty `ref`, or `requires="specification"`. Validate each with `progress-core` before stage and again on pinned material before fold. Exercise all three choices across the four formats and compare exact selected metadata in preview, stage and folded bytes; drop an external `ref` or reorder requirements and assert refusal with unchanged native baseline. After all chained gates pass fold just TRACK-F-KIRO-AND-SCHEMAS status via pinned enclosing import section preserving siblings.

**Not in this entry.** No new execution engine, remote resolution or full language compiler.

**Host completion gate.** Replace only `<TRACK-F-KIRO-AND-SCHEMAS fact="true" status="spec/done" requires="implementation,verification">` with `<TRACK-F-KIRO-AND-SCHEMAS fact="true" status="impl/done" requires="implementation,verification">`. Reserve only `vibevm/vibespecs/changes/adopt-track-f-external-sdd-5/**` for this entry’s ZERO-BYPASS declaration, payload and pin(s). Create the change with the matching bounded ID, review/check against the actual committed merge target, plan-only, then apply/close. Diff resulting PROP bytes against the original: only the named status tag(s) may change, all sibling IDs/content preserved. Before folding attach `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-KIRO-AND-SCHEMAS")]` to the corresponding proving test(s); a status-only edit is not evidence.

**Size budget (authored lines).** 180 tokenizer/readers, 165 library fixtures/tests, 85 shared CLI fold case, 55 scaffold/edges; count tests, fixtures and host scaffold. Hard ceiling 500.

Entries that write crates/vibe-workflow/src/tracks/import_schemas.rs run one after another.
Entries that write crates/vibe-workflow/src/tracks/import_proto_ddl.rs run one after another.
Entries that write crates/vibe-workflow/tests/import_boundaries.rs run one after another.
Entries that write crates/vibe-cli/tests/import_fold.rs run one after another.
Entries that write vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml run one after another.
