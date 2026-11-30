# POLY-OVERLAY-DELTA-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_core::manifest::change::ChangeDelta::parse_str` reads a `delta.toml` into operations in file order and refuses every broken field rule with a `DeltaError` that names its kind, the operation and the key.

**Write.** `crates/vibe-core/src/manifest/change/delta.rs`, `crates/vibe-core/src/manifest/change/delta_cases.rs`, `crates/vibe-core/src/manifest/change/mod.rs`, `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-core --lib manifest::change::delta_cases`

**Depends on.** none

**Read first.**
- `crates/vibe-core/src/manifest/change/mod.rs` (`ChangeError` and `invalid`: the error style to mirror; `ChangeManifest::coordinate`; the `mod`/`pub use` block at the end)
- `crates/vibe-core/src/manifest/change/validation.rs` (`digest`: the `sha256:` + 64 lowercase hex test to copy)
- `crates/vibe-core/src/manifest/change/m_02_b_2_cases.rs` (fn `change`: the test fixture to copy; `TEXT` include)
- `crates/vibe-core/src/manifest/change/identity.rs` (doctest style with hidden `# let` setup lines)
- `crates/vibe-core/src/manifest/declarant_path.rs` (`declarant_path`)
- `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` (facts OPERATION-TARGET-FORM, DELTA-DOCUMENT, DELTA-FIELD-RULES, DELTA-READ-REFUSALS, DELTA-PAYLOAD)

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-DOCUMENT, spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-FIELD-RULES, spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-TARGET-FORM. Status: OPERATION-TARGET-FORM, DELTA-DOCUMENT and DELTA-FIELD-RULES become impl/done in this entry. DELTA-READ-REFUSALS and DELTA-PAYLOAD stay spec/done: the payload file content is checked by POLY-OVERLAY-MODEL-1.

**Decisions already made.**
- New file `delta.rs`. Line 1: `//! The native delta document of a change (PROP-080); reading it grants no write.` Line 2: `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-DOCUMENT");`. Imports: `use super::{ChangeManifest, declarant_path};`, `use std::{collections::BTreeSet, fmt, path::Path};`.
- Public items, each with a compiled doctest (vibe-core is in `gated_pub_doctest`) and the edge `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-FIELD-RULES")]` on `ChangeDelta::parse_str`:
  - `pub const DELTA_FILE: &str = "delta.toml";` and `pub const PAYLOAD_DIR: &str = "payload";`
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)] pub enum OperationClass { Add, Replace, Retext, Remove, Rename, Move }` with `pub const ALL: [OperationClass; 6]` (that order), `pub fn as_str(self) -> &'static str` (`add`, `replace`, `retext`, `remove`, `rename`, `move`) and `pub fn parse(text: &str) -> Option<Self>` (exact lowercase match over `ALL`).
  - `#[derive(Debug, Clone, PartialEq, Eq, Hash)] pub enum BasePin { Digest(String), Absent, Unpinned }` with `pub fn as_wire(&self) -> Option<&str>`: `Digest(d)` gives `Some(d)`, `Absent` gives `Some("absent")`, `Unpinned` gives `None`.
  - `#[derive(Debug, Clone, PartialEq, Eq)] pub struct Operation { pub id: String, pub class: OperationClass, pub target: String, pub parent: Option<String>, pub base: BasePin, pub to_key: Option<String>, pub reason: Option<String>, pub heir: Option<String>, pub payload: Option<String> }`.
  - `#[derive(Debug, Clone, Default, PartialEq, Eq)] pub struct ChangeDelta { operations: Vec<Operation> }` with `pub fn parse_str(text: &str, change: &ChangeManifest) -> Result<Self, DeltaError>` and `pub fn operations(&self) -> &[Operation]` (file order).
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum DeltaErrorKind { Syntax, UnknownEpoch, OperationId, DuplicateId, Class, Field, Target, Base, Payload }` with `pub fn as_str(self) -> &'static str` giving `syntax`, `unknown-epoch`, `operation-id`, `duplicate-id`, `class`, `field`, `target`, `base`, `payload`, and `impl fmt::Display` writing `as_str()`.
  - The error, a thiserror struct with the edge `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-READ-REFUSALS")]`:
    ```
    #[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
    #[error(
        "violates REQ spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-READ-REFUSALS: {kind} refusal at operation {operation} key {key}: {reason} ; fix: correct that key in delta.toml"
    )]
    pub struct DeltaError {
        pub kind: DeltaErrorKind,
        pub operation: String,
        pub key: String,
        pub reason: &'static str,
    }
    ```
- `operation` in a `DeltaError` is the operation's `id` value when its table has a string `id` (valid or not), otherwise `#<n>` with the 1-based position in the file; a refusal of the whole document uses the word `document`.
- Parsing: `toml::from_str::<toml::Table>(text)`. The checks run in exactly this order and the first failure is returned:
  1. Not TOML: `Syntax`, `document`, key `document`, reason `not a TOML document`.
  2. A root key other than `schema` and `operation` (the alphabetically first one): `Field`, `document`, that key, `unknown key`.
  3. `schema` absent: `Syntax`, key `schema`, `missing integer schema`; not an integer: `Syntax`, `schema is not an integer`; an integer other than 1: `UnknownEpoch`, `unsupported delta epoch`.
  4. `operation` present and not an array: `Syntax`, key `operation`, `operation is not an array of tables`; an element that is not a table: `Syntax`, operation `#<n>`, key `operation`, same reason. No `operation` key means no operations.
  5. Per operation, in file order: a key outside `id`, `class`, `target`, `parent`, `base`, `to_key`, `reason`, `heir`, `payload` (alphabetically first): `Field`, `unknown key`. A present key whose value is not a string, checked in that list order: `Syntax`, `value is not a string`.
  6. `id` absent: `Field`, `missing required key`; not matching `op-[a-z0-9-]{1,40}` (prefix `op-`, then 1 to 40 characters each a lowercase ASCII letter, an ASCII digit or `-`): `OperationId`, `operation id must match op-[a-z0-9-]{1,40}`; an id seen in an earlier operation: `DuplicateId`, `two operations have this id`.
  7. `class` absent: `Field`, `missing required key`; `OperationClass::parse` fails: `Class`, `unknown operation class`. `target` absent: `Field`, `missing required key`.
  8. Required keys of the class, checked in the order `parent`, `to_key`, `payload`: `Field`, `missing required key`. Refused keys, checked in the order `parent`, `to_key`, `reason`, `heir`, `payload`: `Field`, `key refused for this class`. Required: `add` needs `parent` and `payload`; `replace` and `retext` need `payload`; `rename` needs `to_key`; `move` needs `parent`. Refused: `parent` for every class except `add` and `move`; `to_key` for every class except `rename`; `reason` and `heir` for every class except `remove`; `payload` for `remove`, `rename`, `move`. `base` is optional for every class.
  9. Addresses, key `target`, then `parent`, then `heir`: `Target`, reason `address breaks the target form`. For `add` and `move`, a `parent` in another document than `target`: `Target`, key `parent`, `parent is in another document than target`.
  10. `to_key` that is empty, has a control character (`char::is_control`) or leading or trailing whitespace: `Field`, key `to_key`, `to_key must be non-empty text without control characters or surrounding whitespace`. `reason` that is empty or has a control character: `Field`, key `reason`, `reason must be non-empty text without control characters`.
  11. `base` present: for `add` it must be exactly `absent`, for every other class `sha256:` followed by 64 lowercase hexadecimal digits; otherwise `Base`, `pin has the wrong form for this class`. Absent `base` gives `BasePin::Unpinned`.
  12. `payload` present: it must be `payload/<name>.xml` with `<name>` of 1 to 60 characters each a lowercase ASCII letter, an ASCII digit or `-`; otherwise `Payload`, `payload path must be payload/<name>.xml`. A payload path named by an earlier operation: `Payload`, `two operations name one payload file`.
- The target form, one private `fn unit_address(value: &str) -> Option<(String, String, Option<String>)>` returning (coordinate `group/name`, document path, id): the text starts with `spec://`; the rest contains no whitespace and none of `%`, `?`, `@`, `~`; it splits at the first `#` into path and id, and the id (when present) matches `[A-Za-z][A-Za-z0-9_-]*` (so it has no `#` and no `.`); the path splits at `/` into at least 3 non-empty segments; the first segment contains `.`; the document path is segments 3 and later joined by `/` and passes `declarant_path(Path::new(..))`. `target` needs an id and the coordinate `change.coordinate()`. `parent` needs the coordinate `change.coordinate()` and may have no id. `heir` needs an id and may name any coordinate.
- Production code has no `unwrap` or `expect` (vibe-core is gated). `delta.rs` must stay under 600 lines; `mod.rs` is 391 lines today (395 after ADV-SDD-CHANGE-WRITE-2) and grows by 4.
- No generated file, wire type or codegen step is involved here. clippy `-D warnings` applies; do not add `#[allow]`.

**Tests and steps.**
1. Create `delta.rs` with the items above. Doctests: on `ChangeDelta` the hidden setup of the `ChangeManifest` doctest in `mod.rs` (representative.toml, `Manifest::parse_str`, `ChangeContext::for_node(&node,".",Some(Path::new("docs/custom-specs")))`, `ChangeId::parse("chg-0123456789abcdef0123456789abcdef")`, `context.directory(&id)`, `ChangeManifest::parse_str`), then `let delta = ChangeDelta::parse_str("schema = 1\n", &change).unwrap(); assert!(delta.operations().is_empty());`. On `DeltaError` and `DeltaErrorKind` the same setup, then `let error = ChangeDelta::parse_str("schema = 2\n", &change).unwrap_err(); assert_eq!(error.kind, DeltaErrorKind::UnknownEpoch); assert_eq!(error.key, "schema");`. On `OperationClass`: `assert_eq!(OperationClass::parse("retext"), Some(OperationClass::Retext)); assert_eq!(OperationClass::Move.as_str(), "move");`. On `BasePin`: `assert_eq!(BasePin::Absent.as_wire(), Some("absent")); assert_eq!(BasePin::Unpinned.as_wire(), None);`. On `Operation`: build one `remove` literal with every field and assert `op.payload.is_none()`.
2. In `mod.rs` add, after the `pub use work::...` line: `mod delta;`, `pub use delta::{BasePin, ChangeDelta, DELTA_FILE, DeltaError, DeltaErrorKind, Operation, OperationClass, PAYLOAD_DIR};`, `#[cfg(test)]`, `mod delta_cases;`.
3. Create `delta_cases.rs`: `use super::*;`, `use std::path::Path;`, the `ID` and `TEXT` constants of `m_02_b_2_cases.rs`, a `pub(super) fn change() -> ChangeManifest` identical to its `change(TEXT)` (coordinate `org.fixture/alpha`; `pub(super)` so that later test modules reuse it), and `pub(super) const DELTA: &str` holding exactly these bytes (final newline included):
```
# Authored overlay of the fixture change.
schema = 1

[[operation]]
id = "op-1"
class = "replace"
target = "spec://org.fixture/alpha/common/SESSION#IDLE-TIMEOUT"
base = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
payload = "payload/op-1.xml"

[[operation]]
id = "op-2"
class = "remove"
target = "spec://org.fixture/alpha/common/SESSION#LEGACY-GRACE"
base = "sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
reason = "Superseded by IDLE-TIMEOUT."
heir = "spec://org.fixture/alpha/common/SESSION#IDLE-TIMEOUT"

[[operation]]
id = "op-3"
class = "add"
target = "spec://org.fixture/alpha/common/SESSION#REMEMBER-ME"
parent = "spec://org.fixture/alpha/common/SESSION#REQUIREMENTS"
base = "absent"
payload = "payload/op-3.xml"

[[operation]]
id = "op-4"
class = "rename"
target = "spec://org.fixture/alpha/common/SESSION#LOGOUT"
to_key = "EXPLICIT-LOGOUT"
```
4. Test `delta_reads_operations_in_file_order` (with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-DOCUMENT")]`): `ChangeDelta::parse_str(DELTA, &change())` has ids `["op-1", "op-2", "op-3", "op-4"]`; op-1 is `Replace` with `base == BasePin::Digest(format!("sha256:{}", "a".repeat(64)))` and `payload == Some("payload/op-1.xml".into())`; op-2 has `reason == Some("Superseded by IDLE-TIMEOUT.".into())` and `heir == Some("spec://org.fixture/alpha/common/SESSION#IDLE-TIMEOUT".into())`; op-3 is `Add` with `base == BasePin::Absent` and `parent == Some("spec://org.fixture/alpha/common/SESSION#REQUIREMENTS".into())`; op-4 is `Rename` with `base == BasePin::Unpinned` and `to_key == Some("EXPLICIT-LOGOUT".into())`; and `ChangeDelta::parse_str("schema = 1\n", &change()).unwrap().operations().is_empty()`.
5. Test `delta_refuses_each_kind_naming_operation_and_key` (verifies DELTA-FIELD-RULES). With `let r = |t: &str| ChangeDelta::parse_str(t, &change()).unwrap_err();` and `let o = |body: &str| format!("schema = 1\n[[operation]]\n{body}");`, assert `(e.kind, e.operation.as_str(), e.key.as_str())` for each row:
```
("schema = 1\n[[operation]\n"                                   , Syntax,       "document", "document")
("schema = 2\n"                                                 , UnknownEpoch, "document", "schema")
("schema = 1\nextra = 1\n"                                      , Field,        "document", "extra")
(o("id = 1\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\n"), Syntax, "#1", "id")
(o("id = \"op_1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\n"), OperationId, "op_1", "id")
(format!("{}[[operation]]\nid = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#B\"\n", o("id = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\n")), DuplicateId, "op-1", "id")
(o("id = \"op-1\"\nclass = \"patch\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\n"), Class, "op-1", "class")
(o("id = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\nowner = \"x\"\n"), Field, "op-1", "owner")
(o("id = \"op-1\"\nclass = \"replace\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\n"), Field, "op-1", "payload")
(o("id = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\npayload = \"payload/a.xml\"\n"), Field, "op-1", "payload")
(o("id = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha@1.0.0/common/SESSION#A\"\n"), Target, "op-1", "target")
(o("id = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.other/beta/common/SESSION#A\"\n"), Target, "op-1", "target")
(o("id = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A.B\"\n"), Target, "op-1", "target")
(o("id = \"op-1\"\nclass = \"move\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\nparent = \"spec://org.fixture/alpha/common/OTHER#B\"\n"), Target, "op-1", "parent")
(o("id = \"op-1\"\nclass = \"rename\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\nto_key = \" B\"\n"), Field, "op-1", "to_key")
(o("id = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\nbase = \"absent\"\n"), Base, "op-1", "base")
(o("id = \"op-1\"\nclass = \"add\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\nparent = \"spec://org.fixture/alpha/common/SESSION\"\nbase = \"sha256:00\"\npayload = \"payload/a.xml\"\n"), Base, "op-1", "base")
(o("id = \"op-1\"\nclass = \"retext\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\npayload = \"payloads/a.xml\"\n"), Payload, "op-1", "payload")
(format!("{}[[operation]]\nid = \"op-2\"\nclass = \"retext\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#B\"\npayload = \"payload/a.xml\"\n", o("id = \"op-1\"\nclass = \"retext\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\npayload = \"payload/a.xml\"\n")), Payload, "op-2", "payload")
```
(`Syntax` etc. are `DeltaErrorKind` variants.) Also assert that the `Display` of the `op_1` refusal starts with `violates REQ spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-READ-REFUSALS: operation-id refusal at operation op_1 key id`.
6. Test `delta_class_and_pin_words_round_trip` (verifies DELTA-FIELD-RULES): for every `c` in `OperationClass::ALL`, `OperationClass::parse(c.as_str()) == Some(c)`; `OperationClass::parse("Add") == None`; `BasePin::Digest("sha256:x".into()).as_wire() == Some("sha256:x")`. Then in `PROP-080-overlay-operations-and-fold.xml` replace each of `<OPERATION-TARGET-FORM fact="true" status="spec/done">`, `<DELTA-DOCUMENT fact="true" status="spec/done">` and `<DELTA-FIELD-RULES fact="true" status="spec/done">` with the same text ending in `status="impl/done">`. Run the check, `cargo fmt -p vibe-core` and `cargo clippy -p vibe-core --all-targets -- -D warnings`.

**Not in this entry.** The identity digest (POLY-OVERLAY-DELTA-2), the format registration and corpus (POLY-OVERLAY-DELTA-3), reading payload files or any file at all, and pins.

Entries that write `crates/vibe-core/src/manifest/change/mod.rs`, `delta.rs`, `delta_cases.rs` or `PROP-080-overlay-operations-and-fold.xml` run one after another (ADV-SDD-CHANGE-WRITE-2 also writes `mod.rs`).
