# POLY-OVERLAY-CLOSE-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_core::manifest::change::ClosureRecord` renders `closure.toml` deterministically (byte-identical to the PROP-080 example, operations in ascending id order) and reads it back strictly, and `closure.toml` is the registered format `change-closure` with a corpus read by that reader.

**Write.** `crates/vibe-core/src/manifest/change/closure.rs`, `crates/vibe-core/src/manifest/change/closure_cases.rs`, `crates/vibe-core/src/manifest/change/mod.rs`, `formats/REGISTRY.toml`, `formats/corpora/change-closure/e1/**`, `crates/vibe-wire/src/generated/format_id/**`, `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-core --lib manifest::change::closure_cases`

**Depends on.** POLY-OVERLAY-DELTA-3

**Read first.**
- `crates/vibe-core/src/manifest/change/mod.rs` (`ChangeError` as the error style; the `mod`/`pub use` block)
- `crates/vibe-core/src/manifest/change/validation.rs` (fn `digest`: the `sha256:` + 64 lowercase hex test; it is private to that module, as is the copy in `delta.rs`, and neither file is in this entry's write area, so `closure.rs` defines its own private `fn digest(value: &str) -> bool` with the same body)
- `crates/vibe-core/src/manifest/change/delta_cases.rs` (from POLY-OVERLAY-DELTA-3: test `registered_delta_corpus_uses_the_actual_reader`, the shape to copy)
- `formats/REGISTRY.toml` block `[format.change-delta]` (from POLY-OVERLAY-DELTA-3)
- `xtask/src/codegen/mod.rs` fn `run_codegen` and `tools/jtd-codegen/README.md` (the binary prerequisite)
- `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` (section 7: the example, facts CLOSURE-RECORD, CLOSURE-FORMAT-REGISTRATION)

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-FORMAT-REGISTRATION, spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD (the file shape). Status: CLOSURE-FORMAT-REGISTRATION becomes impl/done in this entry; CLOSURE-RECORD becomes impl/done with the command in POLY-OVERLAY-CLOSE-3.

**Decisions already made.**
- New file `closure.rs`: line 1 `//! The closure record of a fully applied change (PROP-080 section 7); derived, never an input.`, line 2 `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD");`. Items (each public type with a compiled doctest; `change/mod.rs` adds `mod closure;`, `pub use closure::{CLOSURE_FILE, ClosureError, ClosureOperation, ClosureRecord};` and `#[cfg(test)]` `mod closure_cases;`):
  - `pub const CLOSURE_FILE: &str = "closure.toml";`
  - `#[derive(Debug, Clone, PartialEq, Eq)] pub struct ClosureOperation { pub id: String, pub target: String, pub base: Option<String>, pub result: Option<String> }`.
  - `#[derive(Debug, Clone, PartialEq, Eq)] pub struct ClosureRecord { pub change: String, pub delta_identity: String, pub operations: Vec<ClosureOperation> }` with `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD")] pub fn render(&self) -> String` and `pub fn parse_str(text: &str) -> Result<Self, ClosureError>`.
  - `#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)] #[error("violates REQ spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD: closure.toml key {key}: {reason} ; fix: run vibe change close again to rewrite it")] pub struct ClosureError { pub key: String, pub reason: &'static str }` with the edge `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD")]`.
- `render`: the lines `schema = 1`, `change = <s>`, `delta_identity = <s>`; then, for each operation in ascending byte order of `id`, an empty line, `[[operation]]`, `id = <s>`, `target = <s>`, `base = <s>` only when `base` is `Some`, `result = <s>` only when `result` is `Some`. Every line ends with `\n`; `<s>` is `toml::Value::String(value.clone()).to_string()` (a double-quoted TOML string). No time, no author.
- `parse_str` uses private serde types with `#[serde(deny_unknown_fields)]`: root `schema: u32`, `change: String`, `delta_identity: String`, `#[serde(default)] operation: Vec<..>`; operation `id: String`, `target: String`, `base: Option<String>`, `result: Option<String>`. A TOML or shape failure (unknown key included): `ClosureError { key: "document", reason: "not a closure document of the known shape" }`; `schema != 1`: key `schema`, `unsupported closure epoch`; `delta_identity` not `sha256:` + 64 lowercase hex: key `delta_identity`, `identity must be sha256: followed by 64 lowercase hexadecimal digits`; a `base` that is neither `absent` nor such a digest: key `base`, `pin has the wrong form`; a `result` that is not such a digest: key `result`, `result must be a digest`. Operations are returned in file order.
- Registry block, inserted directly after the `[format.change-delta]` block (after its `sunset = "none"` line and the blank line that follows):
```
# The closure record of a fully applied change (PROP-080
# `#CLOSURE-FORMAT-REGISTRATION`): `<spec root>/changes/<id>/closure.toml`,
# written by `vibe change close`.
[format.change-closure]
epoch = 1
schema = "none"
recoverable = false
foreign_parsers = "ours"
unknown_fields = "deny"
corpus = "formats/corpora/change-closure/e1"
sunset = "none"

```
- Corpus files, exact bytes, each ending with a newline: `formats/corpora/change-closure/e1/valid/representative.toml` is the PROP-080 section 7 example:
```
schema = 1
change = "chg-0123456789abcdef0123456789abcdef"
delta_identity = "sha256:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd"

[[operation]]
id = "op-1"
target = "spec://org.acme/auth/common/SESSION#IDLE-TIMEOUT"
base = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
result = "sha256:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"

[[operation]]
id = "op-3"
target = "spec://org.acme/auth/common/SESSION#REMEMBER-ME"
base = "absent"
result = "sha256:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee"
```
  `semantic-gap/unknown-epoch.toml` is the same file with `schema = 2`; `structural-invalid/unknown-key.toml` is the first three lines of the valid file followed by the line `verified = true`.
- Hidden prerequisite: `cargo xtask codegen` needs the gitignored binary `tools/jtd-codegen/jtd-codegen` even for a `schema = "none"` format (`run_codegen` locates it first and regenerates every JTD tree before `emit_format_id`). Copy it from the main checkout's `tools/jtd-codegen/` or install it per `vibevm/vibepacks/org.vibevm.ai-native/jtd-codegen/v1.0.13/README.md`. Expected effect: only `crates/vibe-wire/src/generated/format_id/mod.rs` and `properties.rs` change, gaining `ChangeClosure`.
- No `unwrap`/`expect` in production code. `closure.rs` and `closure_cases.rs` stay under 600 lines. clippy `-D warnings`.

**Tests and steps.**
1. Create `closure.rs` with the doctests: on `ClosureRecord` and `ClosureOperation` render a record with no operation and assert `record.render() == "schema = 1\nchange = \"chg-0123456789abcdef0123456789abcdef\"\ndelta_identity = \"sha256:<64 d>\"\n"` (write the 64 `d` with `"d".repeat(64)` in a `format!`); on `ClosureError` assert `ClosureRecord::parse_str("schema = 2\nchange = \"x\"\ndelta_identity = \"x\"\n").unwrap_err().key == "schema"`. Add the `mod.rs` lines.
2. Insert the registry block and create the three corpus files.
3. Make sure `tools/jtd-codegen/jtd-codegen` exists in the worktree, run `cargo xtask codegen`, keep the changes under `crates/vibe-wire/src/generated/format_id/`.
4. Create `closure_cases.rs` with `use super::*;` and `const VALID: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../formats/corpora/change-closure/e1/valid/representative.toml"));`. Test `closure_renders_the_prop_example_byte_for_byte` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD")]`: a `ClosureRecord` with the example's values whose `operations` are given as op-3 then op-1 renders exactly `VALID`; `ClosureRecord::parse_str(VALID)` gives the record with op-1 first; op-3 parses with `base == Some("absent".into())`.
5. Test `registered_closure_corpus_uses_the_actual_reader` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-FORMAT-REGISTRATION")]`: the registry entry `format.change-closure` has `epoch` 1, `schema` `none`, `recoverable` false, `foreign_parsers` `ours`, `unknown_fields` `deny`, `sunset` `none`; its corpus `valid/representative.toml` parses; `semantic-gap/unknown-epoch.toml` gives key `schema`; `structural-invalid/unknown-key.toml` gives key `document`.
6. In `PROP-080-overlay-operations-and-fold.xml` replace `<CLOSURE-FORMAT-REGISTRATION fact="true" status="spec/done">` with `<CLOSURE-FORMAT-REGISTRATION fact="true" status="impl/done">`. Run the check, then the repository gate the check does not run: `cargo test -p vibe-wire --test format_registry_completeness`. Then `cargo fmt -p vibe-core` and `cargo clippy -p vibe-core --all-targets -- -D warnings`. Commit registry, corpus, generated code, code, test and spec together.

**Not in this entry.** Deciding when a change is closed and writing the file (POLY-OVERLAY-CLOSE-2), the command (POLY-OVERLAY-CLOSE-3), a JTD schema, and a `closure` row in `change.toml`.

Entries that write `crates/vibe-core/src/manifest/change/mod.rs`, `formats/REGISTRY.toml`, `crates/vibe-wire/src/generated/format_id/**` or `PROP-080-overlay-operations-and-fold.xml` run one after another.
