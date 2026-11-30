# POLY-DIALECT-MANIFEST-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_dialect::LoweredManifest::to_toml` writes `LOWERED.toml` in the one byte layout of PROP-081 (root keys, then each `[[document]]` and its `[[document.unit]]` rows, `attrs` as a one-line inline table), and `LoweredManifest::parse` reads any TOML layout of the same keys back into an equal value while refusing unknown keys, missing keys, wrong types, `schema` other than 1, a bad recipe id, space, change, hash, line number or attrs, and unsorted or repeated document paths, each with a typed `ManifestError` that names the key.

**Write.** `crates/vibe-dialect/src/manifest.rs` (new), `crates/vibe-dialect/src/manifest/tests.rs` (new), `crates/vibe-dialect/src/lib.rs`, `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --lib manifest::tests`

**Depends on.** POLY-DIALECT-CRATE-2

**Read first.**
- `crates/vibe-dialect/src/recipe.rs`: `Space` (and `Space::as_str`), `UnitOrigin { id, start_line, end_line, attrs: BTreeMap<String, String> }`.
- `crates/vibe-dialect/src/lib.rs`: the module and re-export lines.
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`: the two `LOWERED.toml` examples before LOWERED-MANIFEST, and LOWERED-MANIFEST, LOWERED-MANIFEST-LAYOUT, LOWERED-MANIFEST-READER, LOWERED-MANIFEST-UNIT-ATTRS, RECIPE-ID (the grammar `[a-z][a-z0-9-]*/[0-9]+(\.[0-9]+)*#[1-9][0-9]*`).
- toml 0.9 (workspace pin): `toml::from_str::<toml::Table>(text)`, `toml::Value::{String, Integer, Array, Table}`, `toml::de::Error::message`.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST-LAYOUT`, `spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST-READER`, and in part `#LOWERED-MANIFEST` (its last sentence, the origin of a dependency's unit, comes with POLY-DIALECT-SCAN) and `#LOWERED-MANIFEST-UNIT-ATTRS` (finished by POLY-DIALECT-TREE-1). Status: LOWERED-MANIFEST-LAYOUT and LOWERED-MANIFEST-READER become impl/done in this entry (step 4).

**Decisions already made.**
- The check before and after the work: no module `manifest::tests` exists today, so the wrapper exits 1. After the work three tests run and pass.
- `crates/vibe-dialect/src/manifest.rs` starts with `//! LOWERED.toml, the manifest of a lowered tree (PROP-081 #LOWERED-MANIFEST): its model, its one byte layout and its strict reader.`, then `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST");`, `use specmark::spec;`, `use std::fmt::Write as _;`, `use crate::recipe::{Space, UnitOrigin};`, and holds exactly these public items (each with a one-line doc comment and `#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST-READER")]`):
  ```rust
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct LoweredManifest {
      pub schema: u32,
      pub recipe: String,
      pub converter_recipe: String,
      pub source_directory: String,
      pub documents: Vec<ManifestDocument>,
  }

  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct ManifestDocument {
      pub path: String,
      pub space: Space,
      pub change: Option<String>,
      pub source: String,
      pub source_sha256: String,
      pub output_sha256: String,
      pub units: Vec<UnitOrigin>,
  }

  #[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
  pub enum ManifestError {
      /// The text is not TOML.
      #[error(
          "LOWERED.toml does not parse: {0}; violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST ; fix: derive the lowered tree again with vibe install or vibe reinstall"
      )]
      Syntax(String),
      /// A key the format does not have, named with its table path.
      #[error(
          "LOWERED.toml has the unknown key `{0}`; violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST ; fix: derive the lowered tree again with vibe install or vibe reinstall"
      )]
      UnknownKey(String),
      /// A required key is absent.
      #[error(
          "LOWERED.toml lacks the key `{0}`; violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST ; fix: derive the lowered tree again with vibe install or vibe reinstall"
      )]
      MissingKey(String),
      /// A key whose value has the wrong type or breaks its rule.
      #[error(
          "LOWERED.toml key `{key}` {reason}; violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST ; fix: derive the lowered tree again with vibe install or vibe reinstall"
      )]
      InvalidValue { key: String, reason: &'static str },
  }
  ```
- Key names in errors carry their table path: root keys bare (`schema`), document keys as `document.<key>`, unit keys as `document.unit.<key>`. The `reason` texts are exactly: wrong type of a string key `must be a string`; `schema` not the integer 1 (any type) `must be the integer 1`; recipe `` must be a recipe id such as `openspec/2.2#1` ``; space `` must be `baseline`, `change` or `closed` ``; change `` must be present exactly when `space` is `change` or `closed` ``; hashes `` must be `sha256:` and 64 lowercase hexadecimal digits ``; a line number that is not an integer in 1..=4294967295 `must be an integer from 1 to 4294967295`; end below start `` must not be below `start_line` ``; `document` or `unit` that is not an array of tables `must be an array of tables`; documents out of order or repeated, reported on `document.path`, `must be sorted in byte order and occur once`; an empty `attrs` `must be a non-empty table`; an attr name or value that breaks the rule, reported on `document.unit.attrs`, `must map names matching [a-z][a-z0-9-]* to non-empty text without control characters`.
- Reader `#[spec(...)] pub fn parse(text: &str) -> Result<LoweredManifest, ManifestError>` (an associated function of `LoweredManifest`): `toml::from_str::<toml::Table>(text)` (error → `Syntax(error.message().to_string())`); unknown keys are checked first at every table (allowed root keys `schema`, `recipe`, `converter_recipe`, `source_directory`, `document`; document keys `path`, `space`, `change`, `source`, `source_sha256`, `output_sha256`, `unit`; unit keys `id`, `start_line`, `end_line`, `attrs`), then the keys in the order of those lists. `document` and `unit` are optional and absent means none; `change` and `attrs` are optional. After all documents are read, the paths must be strictly increasing (byte order). Private helpers: `fn lower_word(text: &str) -> bool` for `[a-z][a-z0-9-]*` (the dialect of a recipe id and attr names) and `fn is_sha256(text: &str) -> bool`.
- Writer `#[spec(implements = "…#LOWERED-MANIFEST-LAYOUT")] pub fn to_toml(&self) -> String`: lines `schema = {schema}`, `recipe = "…"`, `converter_recipe = "…"`, `source_directory = "…"`; per document `\n[[document]]\n` then `path`, `space` (its `as_str`), `change` only when `Some`, `source`, `source_sha256`, `output_sha256`; per unit `\n[[document.unit]]\n` then `id`, `start_line`, `end_line`, and `attrs = { name = "value", other = "value" }` only when non-empty (names in `BTreeMap` order). Strings are written by one helper that wraps in `"` after replacing `\` by `\\` and then `"` by `\"`. Every line ends with `\n`, so the text ends with exactly one line feed. Writing to a `String` cannot fail; use `let _ = writeln!(out, …);` as `crates/vibe-workspace/src/vibedeps/derived.rs` does.
- `src/lib.rs` gains `pub mod manifest;` and `pub use manifest::{LoweredManifest, ManifestDocument, ManifestError};`.
- Gates: gated crate — no `unwrap`/`expect` in production code; `ManifestError` is a thiserror enum with the `#[spec]` edge and messages citing `spec://`; every file starts with `specmark::scope!`. File budget: `manifest.rs` near 290 lines, `manifest/tests.rs` near 200. Run `cargo test -p vibe-dialect`, `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Create `src/manifest.rs` as decided with `#[cfg(test)] mod tests;` at its end; extend `src/lib.rs`.
2. Create `crates/vibe-dialect/src/manifest/tests.rs` exactly:
   ```rust
   //! LOWERED.toml: the one layout, any layout read back, and every refusal.

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST-READER");

   use super::*;
   use std::collections::BTreeMap;

   fn hash(digit: char) -> String {
       format!("sha256:{}", digit.to_string().repeat(64))
   }

   fn unit(id: &str, start_line: u32, end_line: u32) -> UnitOrigin {
       UnitOrigin {
           id: id.to_string(),
           start_line,
           end_line,
           attrs: BTreeMap::new(),
       }
   }

   fn example() -> LoweredManifest {
       let mut story = unit("US1", 21, 34);
       story.attrs.insert("priority".to_string(), "P1".to_string());
       LoweredManifest {
           schema: 1,
           recipe: "openspec/2.2#1".to_string(),
           converter_recipe: "specdoc/4".to_string(),
           source_directory: "openspec".to_string(),
           documents: vec![
               ManifestDocument {
                   path: "007-remember-me/spec".to_string(),
                   space: Space::Change,
                   change: Some("007-remember-me".to_string()),
                   source: "specs/007-remember-me/spec.md".to_string(),
                   source_sha256: hash('3'),
                   output_sha256: hash('4'),
                   units: vec![story],
               },
               ManifestDocument {
                   path: "session".to_string(),
                   space: Space::Baseline,
                   change: None,
                   source: "specs/session/spec.md".to_string(),
                   source_sha256: hash('1'),
                   output_sha256: hash('2'),
                   units: vec![
                       unit("Purpose", 3, 5),
                       unit("Requirements", 7, 21),
                       unit("Idle_timeout", 9, 21),
                       unit("Idle_timeout-s-Active_session_is_kept", 13, 16),
                       unit("Idle_timeout-s-Session_ends_when_idle", 18, 21),
                   ],
               },
           ],
       }
   }

   const EXPECTED: &str = r##"schema = 1
   recipe = "openspec/2.2#1"
   converter_recipe = "specdoc/4"
   source_directory = "openspec"

   [[document]]
   path = "007-remember-me/spec"
   space = "change"
   change = "007-remember-me"
   source = "specs/007-remember-me/spec.md"
   source_sha256 = "sha256:3333333333333333333333333333333333333333333333333333333333333333"
   output_sha256 = "sha256:4444444444444444444444444444444444444444444444444444444444444444"

   [[document.unit]]
   id = "US1"
   start_line = 21
   end_line = 34
   attrs = { priority = "P1" }

   [[document]]
   path = "session"
   space = "baseline"
   source = "specs/session/spec.md"
   source_sha256 = "sha256:1111111111111111111111111111111111111111111111111111111111111111"
   output_sha256 = "sha256:2222222222222222222222222222222222222222222222222222222222222222"

   [[document.unit]]
   id = "Purpose"
   start_line = 3
   end_line = 5

   [[document.unit]]
   id = "Requirements"
   start_line = 7
   end_line = 21

   [[document.unit]]
   id = "Idle_timeout"
   start_line = 9
   end_line = 21

   [[document.unit]]
   id = "Idle_timeout-s-Active_session_is_kept"
   start_line = 13
   end_line = 16

   [[document.unit]]
   id = "Idle_timeout-s-Session_ends_when_idle"
   start_line = 18
   end_line = 21
   "##;

   fn base() -> String {
       format!(
           "schema = 1\nrecipe = \"openspec/2.2#1\"\nconverter_recipe = \"specdoc/4\"\nsource_directory = \"openspec\"\n\n[[document]]\npath = \"session\"\nspace = \"baseline\"\nsource = \"specs/session/spec.md\"\nsource_sha256 = \"{}\"\noutput_sha256 = \"{}\"\n\n[[document.unit]]\nid = \"Idle_timeout\"\nstart_line = 9\nend_line = 21\n",
           hash('1'),
           hash('2')
       )
   }

   fn invalid(key: &str, reason: &'static str) -> ManifestError {
       ManifestError::InvalidValue {
           key: key.to_string(),
           reason,
       }
   }

   #[test]
   fn the_writer_emits_the_one_layout() {
       assert_eq!(example().to_toml(), EXPECTED);
   }

   #[test]
   fn the_reader_takes_any_layout_and_round_trips() {
       assert_eq!(LoweredManifest::parse(EXPECTED), Ok(example()));
       let inline = format!(
           "recipe = \"openspec/2.2#1\"\nschema = 1\nsource_directory = \"openspec\"\nconverter_recipe = \"specdoc/4\"\ndocument = [ {{ space = \"baseline\", path = \"session\", source = \"specs/session/spec.md\", output_sha256 = \"{}\", source_sha256 = \"{}\", unit = [ {{ end_line = 21, id = \"Idle_timeout\", start_line = 9 }} ] }} ]\n",
           hash('2'),
           hash('1')
       );
       let parsed = LoweredManifest::parse(&inline).unwrap();
       assert_eq!(LoweredManifest::parse(&base()), Ok(parsed.clone()));
       assert_eq!(LoweredManifest::parse(&parsed.to_toml()), Ok(parsed));
       let empty = "schema = 1\nrecipe = \"speckit/1.4#1\"\nconverter_recipe = \"specdoc/4\"\nsource_directory = \".\"\n";
       let tree = LoweredManifest::parse(empty).unwrap();
       assert!(tree.documents.is_empty());
       assert_eq!(tree.to_toml(), empty);
   }

   #[test]
   fn the_reader_refuses_every_broken_manifest() {
       let good = base();
       let second = |path: &str| {
           format!(
               "{good}\n[[document]]\npath = \"{path}\"\nspace = \"baseline\"\nsource = \"specs/x/spec.md\"\nsource_sha256 = \"{}\"\noutput_sha256 = \"{}\"\n",
               hash('1'),
               hash('2')
           )
       };
       let attrs = |table: &str| good.replace("end_line = 21", &format!("end_line = 21\nattrs = {table}"));
       let words = "must map names matching [a-z][a-z0-9-]* to non-empty text without control characters";
       let cases: Vec<(String, ManifestError)> = vec![
           (format!("extra = 1\n{good}"), ManifestError::UnknownKey("extra".into())),
           (good.replace("end_line = 21", "end_line = 21\nweight = 2"), ManifestError::UnknownKey("document.unit.weight".into())),
           (good.replace("recipe = \"openspec/2.2#1\"\n", ""), ManifestError::MissingKey("recipe".into())),
           (good.replace("schema = 1", "schema = \"1\""), invalid("schema", "must be the integer 1")),
           (good.replace("schema = 1", "schema = 2"), invalid("schema", "must be the integer 1")),
           (good.replace("openspec/2.2#1", "openspec/2.2"), invalid("recipe", "must be a recipe id such as `openspec/2.2#1`")),
           (good.replace("path = \"session\"", "path = 3"), invalid("document.path", "must be a string")),
           (good.replace("space = \"baseline\"", "space = \"open\""), invalid("document.space", "must be `baseline`, `change` or `closed`")),
           (good.replace("space = \"baseline\"", "space = \"baseline\"\nchange = \"x\""), invalid("document.change", "must be present exactly when `space` is `change` or `closed`")),
           (good.replace("space = \"baseline\"", "space = \"change\""), invalid("document.change", "must be present exactly when `space` is `change` or `closed`")),
           (good.replace("sha256:1111", "sha256:AAAA"), invalid("document.source_sha256", "must be `sha256:` and 64 lowercase hexadecimal digits")),
           (good.replace("start_line = 9", "start_line = 0"), invalid("document.unit.start_line", "must be an integer from 1 to 4294967295")),
           (good.replace("end_line = 21", "end_line = 8"), invalid("document.unit.end_line", "must not be below `start_line`")),
           (second("alpha"), invalid("document.path", "must be sorted in byte order and occur once")),
           (second("session"), invalid("document.path", "must be sorted in byte order and occur once")),
           (attrs("{}"), invalid("document.unit.attrs", "must be a non-empty table")),
           (attrs("{ Priority = \"P1\" }"), invalid("document.unit.attrs", words)),
           (attrs("{ priority = \"\" }"), invalid("document.unit.attrs", words)),
       ];
       for (text, error) in cases {
           assert_eq!(LoweredManifest::parse(&text), Err(error), "{text}");
       }
       assert!(matches!(LoweredManifest::parse("schema = "), Err(ManifestError::Syntax(_))));
       let message = ManifestError::MissingKey("recipe".into()).to_string();
       assert!(message.contains("`recipe`"), "{message}");
       assert!(message.contains("spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST"), "{message}");
   }
   ```
   (The raw string `EXPECTED` is written flush left in the file: its lines start at column 0, as the layout requires; rustfmt does not touch string contents.)
3. Run the check (3 passed), then `cargo test -p vibe-dialect`, `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`.
4. In `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` change `status="spec/done"` to `status="impl/done"` in `<LOWERED-MANIFEST-LAYOUT fact="true" status="spec/done">` and `<LOWERED-MANIFEST-READER fact="true" status="spec/done">` (each once). Change no other byte. Commit the Write list together.

**Not in this entry.** Registering the format and its corpus (POLY-DIALECT-MANIFEST-2); computing hashes or rendering a tree (POLY-DIALECT-TREE-1); a serde `Deserialize` for the model.

Entries that write `crates/vibe-dialect/src/lib.rs`, `crates/vibe-dialect/src/manifest.rs` or `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` run one after another.
