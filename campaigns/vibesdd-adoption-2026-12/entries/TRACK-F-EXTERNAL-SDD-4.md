# TRACK-F-EXTERNAL-SDD-4

Planned at commit `04a7a88ee48c460d3547cbfea075ed0f06b4e653`. Line numbers below are hints; find each place by the quoted text or the item name.

**Outcome.** OpenAPI JSON/YAML operations and JSON Schema members retain declared constraints and unresolved references.

**Write.** `crates/vibe-workflow/src/tracks/mod.rs`, `crates/vibe-workflow/src/tracks/import_schemas.rs`, `crates/vibe-workflow/src/tracks/import_dialect.rs`, `crates/vibe-workflow/src/diagnose.rs`, `crates/vibe-workflow/tests/import_boundaries.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workflow --test import_boundaries structured_schema_declarations_are_data -- --exact`

**Depends on.** TRACK-F-EXTERNAL-SDD-3

**Read first.** `crates/vibe-workflow/src/tracks/import_dialect.rs` (ImportPreview and gated selection); `crates/vibe-workflow/src/diagnose.rs` (import_preview); `crates/vibe-workflow/src/tracks/mod.rs` (track modules); `vibevm/vibespecs/common/PROP-096-mcp-prompts-and-external-migration.xml` (TRACK-F-KIRO-AND-SCHEMAS).

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-KIRO-AND-SCHEMAS.

**Decisions already made.** At baseline these modules are absent. Budget ≤500 authored lines; ≤600 per Rust file. Use full-URI specmark scope/implements/verifies edges, fmt, clippy -D warnings, zero new conform findings, doctests for public root items. No domain unwrap/expect, specmap edits, foreign writes or implicit promotion.

**Tests and steps.**
1. Implement import_schemas::preview over the same borrowed input as Kiro. Decode JSON with existing serde_json and preserve source spans for path/method/member locators. Support the YAML indentation-map subset for openapi, paths, operations and scalar operationId; tokenize quoted keys/scalars and comments, respect indentation. Aliases, sequences or malformed indent outside that subset yield source-linked unknown with original bytes, not a guessed operation. No new offline parser dependency. JSON Schema: properties, type, required membership; preserve unhandled declarations/remote `$ref` with diagnostic instead of fetching.
2. Use `orders.openapi.json` and `orders.schema.json` respectively (each one LF-terminated line):
```text
{"openapi":"3.0.3","paths":{"/orders":{"get":{"operationId":"listOrders"}}}}
{"type":"object","properties":{"id":{"type":"string"},"other":{"$ref":"remote.json"}},"required":["id"]}
```
Also `orders.openapi.yaml`:
```yaml
openapi: 3.0.3
paths:
  "/returns": # independent YAML-only operation
    post:
      operationId: createReturn
```
3. Test JSON GET /orders and YAML POST /returns with exact declaration locators, required id, nonrequired field, unresolved reference, malformed indentation, unsupported map value and retained raw unknown source. Reverse actual input slices and compare deterministic rows/diagnostics and byte-identical inputs. Share F-1 target mapping, not a second selection engine. For each OpenAPI or JSON Schema boundary show `status="spec/done"` and the three permitted owner choices: `requires="specification,implementation,verification"`, `requires="specification,external"` with a non-empty `ref`, or `requires="specification"`. Do not infer the choice from the declaration or its `$ref`. In the same test validate each selected tuple through `progress-core` before staging/fold; assert empty/missing external `ref`, noncanonical CSV and an absent selection cannot stage a boundary.

**Not in this entry.** No new execution engine, remote resolution or full language compiler.

**Size budget (authored lines).** 190 structured readers, 85 locator/projection, 160 fixtures/tests; count tests, fixtures and host scaffold. Hard ceiling 500.

Entries that write crates/vibe-workflow/src/tracks/mod.rs run one after another.
Entries that write crates/vibe-workflow/src/tracks/import_schemas.rs run one after another.
Entries that write crates/vibe-workflow/src/tracks/import_dialect.rs run one after another.
Entries that write crates/vibe-workflow/src/diagnose.rs run one after another.
Entries that write crates/vibe-workflow/tests/import_boundaries.rs run one after another.
