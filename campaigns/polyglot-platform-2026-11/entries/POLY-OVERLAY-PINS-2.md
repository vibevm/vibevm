# POLY-OVERLAY-PINS-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_core::manifest::change::plan_delta_pins` rewrites only the `base` values of named operations in a `delta.toml` text — an existing value in place, a missing one as a new line directly after the `target` line with that line's indentation and line ending — and keeps every other byte, comments included.

**Write.** `crates/vibe-core/src/manifest/change/delta.rs`, `crates/vibe-core/src/manifest/change/delta/pin.rs`, `crates/vibe-core/src/manifest/change/delta_pin_cases.rs`, `crates/vibe-core/src/manifest/change/mod.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-core --lib manifest::change::delta_pin_cases`

**Depends on.** POLY-OVERLAY-DELTA-1

**Read first.**
- `crates/vibe-core/src/manifest/change/migration.rs` (fn `plan_change_migration`, present today: `toml_edit::Document::parse`, `Item::as_value`, `Value::span` → one `MigrationTokenEdit` → `crate::manifest::replay_authored_tokens` → reparse with the real reader; the approach this entry reuses. ADV-SDD-CHANGE-WRITE-2 later adds `rebase.rs` with the same approach; this entry does not need it)
- `crates/vibe-core/src/manifest/migration.rs` (`MigrationTokenEdit` fields `field`, `before_span`, `before_token`, `after_token`; `replay_authored_tokens` is `pub(crate)`) and `crates/vibe-core/src/manifest/migration/replay.rs` (`replay_edits`: edits sorted by start, an insertion is `start == end` with a non-empty `after_token`)
- `crates/vibe-core/src/manifest/change/delta.rs` (from POLY-OVERLAY-DELTA-1: `ChangeDelta::parse_str`, `DeltaError`, `DeltaErrorKind`)
- `crates/vibe-core/src/manifest/change/delta_cases.rs` (from POLY-OVERLAY-DELTA-1: fn `change`)
- `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` (fact PIN-COMMAND)

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND (the byte law of writing pins). No status changes in this entry: PIN-COMMAND becomes impl/done with the command in POLY-OVERLAY-PINS-3.

**Decisions already made.**
- The planner lives in vibe-core because `replay_authored_tokens` is `pub(crate)` there, exactly as `plan_change_migration` uses it. It is a child module of `delta.rs` (budget): `delta.rs` gains `mod pin;` and `pub use pin::{DeltaPin, DeltaPinPlan, plan_delta_pins};`; `change/mod.rs` extends its `pub use delta::{...}` with `DeltaPin, DeltaPinPlan, plan_delta_pins` and adds `#[cfg(test)]` `mod delta_pin_cases;`.
- `pin.rs`: line 1 `//! Pure pin proposal over the exact token replay law; it grants no write.`, line 2 `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND");`. Items, each public type with a compiled doctest (vibe-core is in `gated_pub_doctest`):
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub struct DeltaPin<'a> { pub operation: &'a str, pub base: &'a str }` — the operation id and the new `base` wire value (`absent` or a digest).
  - `#[derive(Debug, Clone, PartialEq, Eq)] pub struct DeltaPinPlan { pub before: String, pub after: String, pub edits: Vec<crate::manifest::MigrationTokenEdit> }`.
  - `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND")] pub fn plan_delta_pins(text: &str, change: &ChangeManifest, pins: &[DeltaPin<'_>]) -> Result<DeltaPinPlan, DeltaError>`.
- Algorithm: (1) `ChangeDelta::parse_str(text, change)?`. (2) `toml_edit::Document::parse(text)`; failure: `DeltaError { kind: Syntax, operation: "document", key: "document", reason: "not a TOML document" }`. (3) When `pins` is non-empty, `document.get("operation").and_then(toml_edit::Item::as_array_of_tables)`; `None`: `DeltaError { kind: Syntax, operation: "document", key: "operation", reason: "pins are written only into [[operation]] tables" }`. (4) For each pin, the table whose `id` string equals `pin.operation`; none: `DeltaError { kind: OperationId, operation: pin.operation, key: "id", reason: "no operation has this id" }`. (5) If the table has `base`: one edit replacing exactly its value span (the span of a parsed string covers its quotes) with `format!("\"{}\"", pin.base)`, `field: "operation.base"`. Otherwise one insertion edit after the `target` line: let `s` be the span of the `target` value; the line start is one past the last `\n` before `s.start` (or 0); the indentation is the run of spaces and tabs at the line start; if a `\n` exists at or after `s.end` at index `n`, insert at `n + 1` the text `format!("{indent}base = \"{}\"{ending}", pin.base)` where `ending` is `\r\n` when the byte before `n` is `\r`, else `\n`; if no `\n` follows, insert at `text.len()` the text `format!("\n{indent}base = \"{}\"", pin.base)`. An insertion edit has `before_span: p..p`, `before_token: String::new()`. A value or span that is missing: `DeltaError { kind: Syntax, operation: pin.operation, key: "target"` (or `"base"`) `, reason: "token has no exact span" }`. (6) Drop every edit whose `before_token == after_token`, sort by `before_span.start`, `crate::manifest::replay_authored_tokens(text, &edits)`; failure: `DeltaError { kind: Syntax, operation: "document", key: "document", reason: "exact token edit refused" }`. (7) `ChangeDelta::parse_str(&after, change)?` and return `DeltaPinPlan { before: text.into(), after, edits }`. With no edits `after == before`.
- Pure: no file is read or written. No `unwrap`/`expect` in production code. `pin.rs` and `delta_pin_cases.rs` stay under 600 lines; `delta.rs` grows by 2 lines. clippy `-D warnings`.

**Tests and steps.**
1. Create `pin.rs` with the items above. Doctests: on `DeltaPin` `let p = DeltaPin { operation: "op-1", base: "absent" }; assert_eq!(p.base, "absent");`; on `DeltaPinPlan` and `plan_delta_pins` the hidden `ChangeManifest` setup of the `ChangeDelta` doctest, then `let text = "schema = 1\n[[operation]]\nid = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\n"; let plan = plan_delta_pins(text, &change, &[DeltaPin { operation: "op-1", base: &format!("sha256:{}", "c".repeat(64)) }]).unwrap(); assert_eq!(plan.edits.len(), 1); assert!(plan.after.ends_with(&format!("#A\"\nbase = \"sha256:{}\"\n", "c".repeat(64))));`.
2. Add the module lines to `delta.rs` and `mod.rs`.
3. Create `delta_pin_cases.rs` with `use super::*;` and `use super::delta_cases::change;` (`change` is `pub(super)` since POLY-OVERLAY-DELTA-1). `const TEXT: &str` with exactly these bytes (final newline included; the third table is indented by two spaces):
```
# Pins written by vibe change pin.
schema = 1

[[operation]]
id = "op-1"
class = "replace"
target = "spec://org.fixture/alpha/common/SESSION#IDLE-TIMEOUT" # the timeout rule
payload = "payload/op-1.xml"

[[operation]]
id = "op-2"
class = "remove"
target = "spec://org.fixture/alpha/common/SESSION#LEGACY-GRACE"
base = "sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"

  [[operation]]
  id = "op-3"
  class = "add"
  target = "spec://org.fixture/alpha/common/SESSION#REMEMBER-ME"
  parent = "spec://org.fixture/alpha/common/SESSION#REQUIREMENTS"
  payload = "payload/op-3.xml"
```
4. Test `pins_are_inserted_after_the_target_line_and_replaced_in_place` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND")]`: let `c = format!("sha256:{}", "c".repeat(64))`, `d = format!("sha256:{}", "d".repeat(64))`; `plan_delta_pins(TEXT, &change(), &[DeltaPin { operation: "op-1", base: &c }, DeltaPin { operation: "op-2", base: &d }, DeltaPin { operation: "op-3", base: "absent" }])` gives `edits.len() == 3` and `after` equal to `TEXT` with three changes: the line `base = "<c>"` + `\n` inserted directly after the line ending in `# the timeout rule`; the `b` digest replaced by the `d` digest; and the line `  base = "absent"` + `\n` (two leading spaces) inserted directly after the line `  target = "spec://org.fixture/alpha/common/SESSION#REMEMBER-ME"`. Build the expected text with `TEXT.replacen(..)` calls on those exact lines, and also assert `ChangeDelta::parse_str(&plan.after, &change()).unwrap().operations()[2].base == BasePin::Absent`.
5. Test `pins_keep_crlf_endings_and_skip_unchanged_values` (same edge): with `let t = "schema = 1\r\n\r\n[[operation]]\r\nid = \"op-1\"\r\nclass = \"remove\"\r\ntarget = \"spec://org.fixture/alpha/common/SESSION#LEGACY-GRACE\"\r\n";` a pin `c` gives `after == format!("{t}base = \"{c}\"\r\n")`. Planning the same pin again on that `after` gives no edit and `after == before`. With `let u = "schema = 1\n[[operation]]\nid = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#LEGACY-GRACE\"";` (no final newline) a pin `c` gives `after == format!("{u}\nbase = \"{c}\"")`.
6. Test `pins_refuse_an_unknown_operation` (same edge): a pin `{ operation: "op-9", base: "absent" }` on `TEXT` gives `kind == DeltaErrorKind::OperationId`, `operation == "op-9"`, `key == "id"`; and a pin `{ operation: "op-1", base: "absent" }` gives `kind == DeltaErrorKind::Base` (the reparse refuses `absent` for a `replace`). Run the check, `cargo fmt -p vibe-core` and `cargo clippy -p vibe-core --all-targets -- -D warnings`.

**Not in this entry.** Computing pin values (POLY-OVERLAY-PINS-1), writing the file and the CLI (POLY-OVERLAY-PINS-3), pins of a dialect change (`vibe-change.toml`, POLY-WRITEBACK-PINS), and a generic TOML editing helper.

Entries that write `crates/vibe-core/src/manifest/change/mod.rs` or `delta.rs` run one after another.
