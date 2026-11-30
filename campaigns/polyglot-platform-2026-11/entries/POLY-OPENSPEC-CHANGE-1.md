# POLY-OPENSPEC-CHANGE-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_core::manifest::change::ChangePins::parse_str` reads a `vibe-change.toml` (the pins of an OpenSpec change) into its recipe id and its pins, refuses every broken rule of PROP-082 PINS-READ-REFUSALS with a `PinsError` that names its kind, the pin and the key, and the file is the registered format `change-pins` with a corpus that a test reads through this reader.

**Write.** `crates/vibe-core/src/manifest/change/pins.rs` (new), `crates/vibe-core/src/manifest/change/pins_cases.rs` (new), `crates/vibe-core/src/manifest/change/mod.rs`, `formats/REGISTRY.toml`, `formats/corpora/change-pins/e1/**`, `crates/vibe-wire/src/generated/format_id/**`, `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-core --lib manifest::change::pins_cases`

**Depends on.** POLY-OVERLAY-DELTA

**Read first.**
- `crates/vibe-core/src/manifest/change/delta.rs` (exists once POLY-OVERLAY-DELTA is done): `OperationClass` (`Add`, `Replace`, `Retext`, `Remove`, `Rename`, `Move`; `as_str`, `parse`), `BasePin` (`Digest(String)`, `Absent`, `Unpinned`), and `DeltaError`/`DeltaErrorKind` (the error style to mirror).
- `crates/vibe-core/src/manifest/change/mod.rs`: the `mod`/`pub use` lines at the end, including those POLY-OVERLAY-DELTA added for `delta`.
- `crates/vibe-core/src/manifest/change/validation.rs`: `fn digest` (the `sha256:` + 64 lowercase hex test to copy).
- `crates/vibe-core/src/manifest/change/m_02_b_2_cases.rs`: fn `registered_work_corpus_uses_the_actual_structural_reader` (the corpus test to copy).
- `formats/REGISTRY.toml`: the block `[format.change-work]`.
- `crates/vibe-wire/tests/format_registry_completeness.rs`: fn `format_id_completeness`.
- `xtask/src/codegen/mod.rs`: fn `run_codegen` (it calls `find_jtd_codegen` first); `tools/jtd-codegen/README.md`.
- `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` section `<pins>`: PINS-FILE, PINS-READ-REFUSALS, PINS-FILE-FORMAT-REGISTRATION.

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-082#PINS-FILE, spec://org.vibevm.core/vibevm/common/PROP-082#PINS-READ-REFUSALS, spec://org.vibevm.core/vibevm/common/PROP-082#PINS-FILE-FORMAT-REGISTRATION. Status: PINS-FILE-FORMAT-REGISTRATION becomes impl/done in this entry (step 6). PINS-READ-REFUSALS waits for the recipe's diagnostic (POLY-OPENSPEC-CHANGE-6); PINS-FILE also speaks of the writer and the archive move (POLY-WRITEBACK).

**Decisions already made.**
- New file `pins.rs`. Line 1: `//! The pins file of a dialect change (PROP-082 section 7): vibe-change.toml, written only by vibe change pin; reading it grants no write.` Line 2: `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#PINS-FILE");`. Imports: `use super::{BasePin, OperationClass};` and `use std::{collections::BTreeSet, fmt};`.
- Public items, each with a compiled doctest (vibe-core is in `gated_pub_doctest`); `ChangePins::parse_str` carries `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#PINS-READ-REFUSALS")]`:
  - `pub const PINS_FILE: &str = "vibe-change.toml";`
  - `#[derive(Debug, Clone, PartialEq, Eq)] pub struct Pin { pub capability: String, pub class: OperationClass, pub key: String, pub base: BasePin }`. `base` is `BasePin::Absent` for `add` and `BasePin::Digest(..)` otherwise; the reader never gives `Unpinned`.
  - `#[derive(Debug, Clone, PartialEq, Eq)] pub struct ChangePins { pub recipe: String, pub pins: Vec<Pin> }` with `pub fn parse_str(text: &str) -> Result<ChangePins, PinsError>`; pins keep file order; the reader does not check the grammar of `recipe` (PINS-RECIPE compares it).
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum PinsErrorKind { Syntax, UnknownEpoch, Field, Class, Base, Duplicate }` with `pub fn as_str(self) -> &'static str` (`syntax`, `unknown-epoch`, `field`, `class`, `base`, `duplicate`) and `impl fmt::Display` writing `as_str()`.
  - The error, with `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#PINS-READ-REFUSALS")]`:
    ```rust
    #[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
    #[error(
        "violates REQ spec://org.vibevm.core/vibevm/common/PROP-082#PINS-READ-REFUSALS: {kind} refusal at {at} key {key}: {reason} ; fix: correct vibe-change.toml or rewrite it with vibe change pin --refresh"
    )]
    pub struct PinsError {
        pub kind: PinsErrorKind,
        pub at: String,
        pub key: String,
        pub reason: &'static str,
    }
    ```
    `at` is `document` for the root and `pin #<n>` (1-based position) for a pin.
- Parsing: `toml::from_str::<toml::Table>(text)`. Checks in exactly this order; the first failure is returned:
  1. Not TOML: `Syntax`, `document`, key `document`, `not a TOML document`.
  2. A root key other than `schema`, `recipe`, `pin` (the alphabetically first one): `Field`, `document`, that key, `unknown key`.
  3. `schema` absent: `Field`, key `schema`, `missing required key`; not an integer: `Syntax`, `schema is not an integer`; an integer other than 1: `UnknownEpoch`, `unsupported pins epoch`.
  4. `recipe` absent: `Field`, key `recipe`, `missing required key`; not a string: `Syntax`, `value is not a string`.
  5. `pin` present and not an array: `Syntax`, `document`, key `pin`, `pin is not an array of tables`; an element that is not a table: `Syntax`, `pin #<n>`, key `pin`, the same reason. No `pin` key means no pins.
  6. Per pin, in file order: a key outside `capability`, `class`, `key`, `base` (alphabetically first): `Field`, `unknown key`; then, in the order `capability`, `class`, `key`, `base`, an absent one: `Field`, `missing required key`; then, in the same order, a value that is not a string: `Syntax`, `value is not a string`.
  7. `class` other than exactly `add`, `replace`, `remove`, `rename`: `Class`, key `class`, `class must be add, replace, remove or rename` (`retext` and `move` are refused).
  8. Empty `capability`, then empty `key`: `Field`, that key, `value is empty`.
  9. `base`: exactly `absent` for `add`; `sha256:` followed by 64 lowercase hexadecimal digits (a local `fn is_digest`, the same test as `digest` in `validation.rs`) for the other classes; otherwise `Base`, key `base`, `pin has the wrong form for this class`.
  10. A pin with the same capability, class and key as an earlier pin: `Duplicate`, key `key`, `two pins have the same capability, class and key`.
- `mod.rs`: add, after the `delta` module lines that POLY-OVERLAY-DELTA added, `mod pins;`, `pub use pins::{ChangePins, PINS_FILE, Pin, PinsError, PinsErrorKind};`, `#[cfg(test)]`, `mod pins_cases;`. `mod.rs` grows by 4 lines and stays under 600.
- Registry block, inserted directly after the `[format.change-work]` block (after its `sunset = "none"` line and the blank line that follows it):
  ```
  # The pins of an OpenSpec change (PROP-082 `#PINS-FILE-FORMAT-REGISTRATION`):
  # `changes/<name>/vibe-change.toml`, read by `ChangePins::parse_str`.
  [format.change-pins]
  epoch = 1
  schema = "none"
  recoverable = false
  foreign_parsers = "ours"
  unknown_fields = "deny"
  corpus = "formats/corpora/change-pins/e1"
  sunset = "none"

  ```
- Corpus files, exact bytes, each ending with one LF. `formats/corpora/change-pins/e1/valid/representative.toml`:
  ```
  schema = 1
  recipe = "openspec/2.2#1"

  [[pin]]
  capability = "notifications"
  class = "add"
  key = "Daily digest"
  base = "absent"

  [[pin]]
  capability = "session"
  class = "replace"
  key = "Idle timeout"
  base = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
  ```
  `formats/corpora/change-pins/e1/semantic-gap/duplicate-pin.toml`:
  ```
  schema = 1
  recipe = "openspec/2.2#1"

  [[pin]]
  capability = "session"
  class = "remove"
  key = "Legacy grace"
  base = "sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"

  [[pin]]
  capability = "session"
  class = "remove"
  key = "Legacy grace"
  base = "sha256:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"
  ```
  `formats/corpora/change-pins/e1/semantic-gap/add-with-digest.toml`:
  ```
  schema = 1
  recipe = "openspec/2.2#1"

  [[pin]]
  capability = "session"
  class = "add"
  key = "Remember me"
  base = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
  ```
  `formats/corpora/change-pins/e1/structural-invalid/unknown-key.toml`:
  ```
  schema = 1
  recipe = "openspec/2.2#1"
  done = true
  ```
- Hidden prerequisite: `cargo xtask codegen` needs the gitignored binary `tools/jtd-codegen/jtd-codegen` (`jtd-codegen.exe` on Windows) even for a `schema = "none"` format, because `run_codegen` calls `find_jtd_codegen` first. A fresh worktree lacks it: copy it from the main checkout's `tools/jtd-codegen/` or install it per `vibevm/vibepacks/org.vibevm.ai-native/jtd-codegen/v1.0.13/README.md`. Expected effect: only `crates/vibe-wire/src/generated/format_id/mod.rs` and `properties.rs` change, gaining the variant `ChangePins` (id `change-pins`, epoch 1, recoverable false, foreign parsers `Ours`) in sorted position. Do not hand-edit them.
- Gates: vibe-core is gated: no `unwrap`/`expect` in `pins.rs`; every public type has a doctest; the error cites its `spec://` address; `pins.rs` ends near 230 lines, `pins_cases.rs` near 170. clippy `-D warnings` applies. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Create `pins.rs` with the items above. Doctests: on `ChangePins` and `Pin`, `let pins = ChangePins::parse_str("schema = 1\nrecipe = \"openspec/2.2#1\"\n\n[[pin]]\ncapability = \"session\"\nclass = \"add\"\nkey = \"Remember me\"\nbase = \"absent\"\n").unwrap(); assert_eq!(pins.pins[0].base, BasePin::Absent);`; on `PinsError` and `PinsErrorKind`, `let error = ChangePins::parse_str("schema = 2\nrecipe = \"x\"\n").unwrap_err(); assert_eq!(error.kind, PinsErrorKind::UnknownEpoch); assert_eq!(error.key, "schema");` (each doctest imports `vibe_core::manifest::change::*`).
2. Edit `mod.rs` as decided; insert the registry block; create the four corpus files.
3. Make sure `tools/jtd-codegen/jtd-codegen` exists in the worktree, run `cargo xtask codegen`, keep only the changes under `crates/vibe-wire/src/generated/format_id/`.
4. Create `pins_cases.rs` starting with `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#PINS-READ-REFUSALS");`, then `use super::*;`, `use std::path::Path;`, `const PINS: &str` equal to the bytes of `valid/representative.toml` above, and `fn pin(body: &str) -> String { format!("schema = 1\nrecipe = \"openspec/2.2#1\"\n[[pin]]\n{body}") }`. Tests, each with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#PINS-READ-REFUSALS")]` (the corpus test verifies `#PINS-FILE-FORMAT-REGISTRATION`):
   - `pins_read_in_file_order`: `ChangePins::parse_str(PINS)` gives recipe `openspec/2.2#1` and two pins: `notifications`/`Add`/`Daily digest`/`BasePin::Absent`, then `session`/`Replace`/`Idle timeout`/`BasePin::Digest(format!("sha256:{}", "a".repeat(64)))`; `ChangePins::parse_str("schema = 1\nrecipe = \"openspec/2.2#1\"\n").unwrap().pins.is_empty()`.
   - `pins_refuse_each_kind_naming_pin_and_key`: with `let r = |t: &str| ChangePins::parse_str(t).unwrap_err();` assert `(e.kind, e.at.as_str(), e.key.as_str())` for each row:
     ```
     ("schema = 1\nrecipe = \n".to_string()                                                     , Syntax,       "document", "document")
     ("schema = 2\nrecipe = \"x\"\n".to_string()                                                , UnknownEpoch, "document", "schema")
     ("schema = 1\n".to_string()                                                                , Field,        "document", "recipe")
     ("schema = 1\nrecipe = \"x\"\nextra = 1\n".to_string()                                     , Field,        "document", "extra")
     ("schema = \"1\"\nrecipe = \"x\"\n".to_string()                                            , Syntax,       "document", "schema")
     ("schema = 1\nrecipe = \"x\"\npin = 3\n".to_string()                                       , Syntax,       "document", "pin")
     (pin("capability = \"s\"\nclass = \"add\"\nkey = \"K\"\nbase = \"absent\"\nowner = \"x\"\n"), Field,        "pin #1",   "owner")
     (pin("capability = \"s\"\nclass = \"add\"\nkey = \"K\"\n")                                 , Field,        "pin #1",   "base")
     (pin("capability = \"s\"\nclass = \"add\"\nkey = 1\nbase = \"absent\"\n")                  , Syntax,       "pin #1",   "key")
     (pin("capability = \"s\"\nclass = \"retext\"\nkey = \"K\"\nbase = \"absent\"\n")           , Class,        "pin #1",   "class")
     (pin("capability = \"\"\nclass = \"add\"\nkey = \"K\"\nbase = \"absent\"\n")               , Field,        "pin #1",   "capability")
     (pin("capability = \"s\"\nclass = \"replace\"\nkey = \"K\"\nbase = \"absent\"\n")          , Base,         "pin #1",   "base")
     (pin("capability = \"s\"\nclass = \"add\"\nkey = \"K\"\nbase = \"sha256:00\"\n")           , Base,         "pin #1",   "base")
     (format!("{}[[pin]]\ncapability = \"s\"\nclass = \"add\"\nkey = \"K\"\nbase = \"absent\"\n", pin("capability = \"s\"\nclass = \"add\"\nkey = \"K\"\nbase = \"absent\"\n")), Duplicate, "pin #2", "key")
     ```
     (`Syntax` etc. are `PinsErrorKind` variants.) Also assert that the `Display` of the `retext` refusal starts with `violates REQ spec://org.vibevm.core/vibevm/common/PROP-082#PINS-READ-REFUSALS: class refusal at pin #1 key class`.
   - `registered_pins_corpus_uses_the_actual_reader`: read `formats/REGISTRY.toml` from `Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")`, take `registry["format"]["change-pins"]` and assert `epoch` 1, `schema` `none`, `recoverable` false, `foreign_parsers` `ours`, `unknown_fields` `deny`, `sunset` `none`; with `corpus = root.join(entry["corpus"].as_str().unwrap())`, `read_to_string(corpus.join("valid/representative.toml")) == PINS` and it parses into 2 pins; then `("semantic-gap/duplicate-pin.toml", PinsErrorKind::Duplicate)`, `("semantic-gap/add-with-digest.toml", PinsErrorKind::Base)`, `("structural-invalid/unknown-key.toml", PinsErrorKind::Field)` give those error kinds.
5. Run the check, then the gate the check does not run: `cargo test -p vibe-wire --test format_registry_completeness`. Then `cargo fmt -p vibe-core` and `cargo clippy -p vibe-core --all-targets -- -D warnings`.
6. In `PROP-082-openspec-dialect.xml` replace `<PINS-FILE-FORMAT-REGISTRATION fact="true" status="spec/done">` with `<PINS-FILE-FORMAT-REGISTRATION fact="true" status="impl/done">`. Change no other byte. Commit the Write list together.

**Not in this entry.** Writing `vibe-change.toml` or computing pins (POLY-WRITEBACK-PINS), matching pins to operations inside the recipe (POLY-OPENSPEC-CHANGE-6), a JTD schema, and any change to `delta.rs`.

Entries that write `crates/vibe-core/src/manifest/change/mod.rs`, `formats/REGISTRY.toml`, `crates/vibe-wire/src/generated/format_id/**` or `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` run one after another.
