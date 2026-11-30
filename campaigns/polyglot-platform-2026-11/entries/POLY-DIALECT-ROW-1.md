# POLY-DIALECT-ROW-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** A source row with `interpretation = "dialect"` and `dialect`, `edition`, `mount` parses into a `SourceDescriptor` whose `dialect()` returns those three values and writes its eight keys back in the order `directory`, `media`, `interpretation`, `role`, `loading`, `dialect`, `edition`, `mount`; `directory = "."` is admitted for such a row only; every wrong row and every manifest whose dialect rows share a mount or put another row inside a mount directory is refused with the exact message of PROP-081; `check_mount_name` accepts `openspec` and refuses `Open_Spec` with `MountNameError::Grammar` and the seven reserved names with `MountNameError::Reserved`.

**Write.** `crates/vibe-core/src/manifest/source_descriptor/mount.rs` (new), `crates/vibe-core/src/manifest/source_descriptor/mod.rs`, `crates/vibe-core/src/manifest/source_descriptor/dialect_tests.rs` (new), `crates/vibe-core/src/manifest/mod.rs`, `crates/vibe-facts/src/scan/declared.rs`, `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`, `vibevm/vibespecs/common/PROP-079-dialect-names-and-addresses.xml`, `vibevm/vibespecs/common/PROP-072-boot-observability.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-core --lib source_descriptor::dialect_tests`

**Depends on.** none

**Read first.**
- `crates/vibe-core/src/manifest/source_descriptor/mod.rs`: `SourceInterpretation`, `SourceDescriptor` and its accessors, `SourceDescriptorWire`, `impl TryFrom<SourceDescriptorWire> for SourceDescriptor` (the selector, `valid_source_path`, `valid_media` checks and the `valid_pair` match), `impl From<SourceDescriptor> for SourceDescriptorWire`, `valid_source_path`, `declared_sources` (last function of the file).
- `crates/vibe-core/src/manifest/source_descriptor/tests.rs`: the `package(rows)` helper and how a row is written in TOML.
- `crates/vibe-core/src/manifest/mod.rs`: the `pub use source_descriptor::{...}` list.
- `crates/vibe-core/src/manifest/declarant_path.rs`: `DeclarantPathFault::DotSegment` and its `reason()` text "it carries a `.` or `..` segment".
- `crates/vibe-core/src/layout.rs`: `current_specs_root()` (gives `vibevm/vibespecs`); `crates/vibe-core/src/rel_path.rs`: `machine_json_path`.
- `crates/vibe-facts/src/scan/declared.rs`: `observe_source_document`, the exhaustive `match interpretation` with the arm `SourceInterpretation::Opaque | SourceInterpretation::XmlData => {`.
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`: section `<declaring>` (DIALECT-SOURCE-ROW to MOUNT-IS-NOT-A-SOURCE) and AMEND-PROP-072-SOURCE-DESCRIPTOR-GRAMMAR.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-ROW-TYPES`, `spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-ROW-FIELD-RULES`, `spec://org.vibevm.core/vibevm/common/PROP-081#MOUNTS-ARE-UNIQUE`, `spec://org.vibevm.core/vibevm/common/PROP-081#AMEND-PROP-072-SOURCE-DESCRIPTOR-GRAMMAR`, `spec://org.vibevm.core/vibevm/common/PROP-079#MOUNT-NAME`, `spec://org.vibevm.core/vibevm/common/PROP-079#MOUNT-IS-UNIQUE-IN-A-MANIFEST`, and in part `spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-SOURCE-ROW`, `#DIALECT-ADMITTED-PAIR` (their "classifies no file" half comes with POLY-DIALECT-ROW-2 to -4; POLY-DIALECT-ROW-4 flips both) and `#MOUNT-IS-NOT-A-SOURCE` (rule 1 here; rules 2 to 4 later). Status: DIALECT-ROW-TYPES, DIALECT-ROW-FIELD-RULES, MOUNTS-ARE-UNIQUE and AMEND-PROP-072-SOURCE-DESCRIPTOR-GRAMMAR of PROP-081, and MOUNT-NAME and MOUNT-IS-UNIQUE-IN-A-MANIFEST of PROP-079 become impl/done in this entry (step 6).

**Decisions already made.**
- The check before and after the work: today `vibe-core` has no module `source_descriptor::dialect_tests`, so the filter runs zero tests and the wrapper exits 1. After the work six tests run and pass.
- `SourceInterpretation` gains the last variant `Dialect` (wire `dialect` through the existing `rename_all = "kebab-case"`) with this doc line; the five existing variants do not change:
  ```rust
      /// A declared directory written in a dialect edition; it is lowered by its recipe and classifies no file (PROP-081 `#DIALECT-SOURCE-ROW`).
      Dialect,
  ```
- New public struct in `mod.rs`, after `SourceLoading`, re-exported from `vibe_core::manifest`:
  ```rust
  /// The dialect, edition and mount of a dialect source row (PROP-081 `#DIALECT-ROW-TYPES`).
  /// ```
  /// use vibe_core::manifest::SourceDescriptor;
  /// let row: SourceDescriptor = serde_json::from_value(serde_json::json!({
  ///     "directory": "openspec", "media": "text/markdown", "interpretation": "dialect",
  ///     "role": "spec", "loading": "scan",
  ///     "dialect": "openspec", "edition": "2.2", "mount": "openspec"
  /// }))?;
  /// let source = row.dialect().expect("a dialect row");
  /// assert_eq!(source.mount, "openspec");
  /// # Ok::<(), serde_json::Error>(())
  /// ```
  #[derive(Debug, Clone, PartialEq, Eq)]
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-ROW-TYPES")]
  pub struct DialectSource {
      pub dialect: String,
      pub edition: String,
      pub mount: String,
  }
  ```
- `SourceDescriptor` gains the private last field `dialect: Option<DialectSource>` and, in its `impl`, this method:
  ```rust
      /// The dialect, edition and mount; `Some` exactly when the interpretation is `dialect`.
      #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-ROW-TYPES")]
      pub fn dialect(&self) -> Option<&DialectSource> {
          self.dialect.as_ref()
      }
  ```
  `SourceDescriptorWire` gains, after `loading`, three fields `dialect`, `edition`, `mount`, each `Option<String>` with `#[serde(default, skip_serializing_if = "Option::is_none")]`. `From<SourceDescriptor> for SourceDescriptorWire` fills them from the `DialectSource` (all `None` without one). No other struct literal of either type exists outside this file.
- `TryFrom` order: selector (unchanged), then the path check, then the media check (unchanged), then the dialect rules, then the admitted pair. The path check becomes: when the interpretation is `Dialect` and the selector is `SourceSelector::Directory` with the path exactly `.`, `valid_source_path` is not called; every other row calls it as today. `valid_source_path` itself does not change (it is also used by `select_source_rows` and `source_export.rs`).
- The dialect rules are one private function `fn dialect_source(value: &SourceDescriptorWire, selector: &SourceSelector) -> Result<Option<DialectSource>, String>`, called after the media check as `let dialect = dialect_source(&value, &selector)?;`. In this order, the first failing rule returns its message (exact Rust text, no trailing space, `{…}` is the offending value):
  1. interpretation is not `Dialect` and any of the three keys is present: `` source keys `dialect`, `edition` and `mount` belong only to interpretation `dialect` ``; without keys it returns `Ok(None)`.
  2. any key absent: `` a source row with interpretation `dialect` requires `dialect`, `edition` and `mount` ``
  3. selector is `File`: `` a source row with interpretation `dialect` selects a `directory`, never a `file` ``
  4. loading is not `SourceLoading::Scan`: `` a source row with interpretation `dialect` requires loading `scan` ``
  5. `dialect` breaks `[a-z][a-z0-9-]*` or equals `native`: `` source `dialect` must match [a-z][a-z0-9-]* and must not be `native`, got `{dialect}` ``
  6. `edition` is not `[0-9]+(\.[0-9]+)*` (split at `.`, every part non-empty and all ASCII digits): `` source `edition` must be decimal numbers joined by `.` such as `2.2`, got `{edition}` ``
  7. `check_mount_name(mount)` fails: `` source `mount` must match [a-z][a-z0-9-]* and must not be boot, changes, common, modules, flows, skills or examples, got `{mount}` ``
  Otherwise it returns `Ok(Some(DialectSource { .. }))` with the three strings cloned.
- The `valid_pair` match gains exactly one arm, placed before `_ => false`: `(SourceInterpretation::Dialect, SourceRole::Spec) => value.media == "text/markdown",`. Every other `Dialect` combination falls to the existing message `source media, interpretation and role are incompatible`.
- New file `mount.rs` (module `mod mount;` in `mod.rs`, items re-exported from `mod.rs` and from `vibe_core::manifest`), exactly:
  ````rust
  //! The one mount name check of a dialect source row (PROP-079 `#MOUNT-NAME`,
  //! PROP-081 `#DIALECT-ROW-FIELD-RULES` rule 7). Every crate that checks a
  //! mount name calls [`check_mount_name`]; no second copy of the grammar or of
  //! the reserved names exists.

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-079#MOUNT-NAME");

  use specmark::spec;

  use crate::layout;

  /// The mount names a dialect row may not use: directories the specs root
  /// already gives a meaning.
  pub const RESERVED_MOUNT_NAMES: [&str; 7] = [
      "boot", "changes", "common", "modules", "flows", "skills", "examples",
  ];

  /// Why a mount name is refused. The grammar is checked before the reserved names.
  ///
  /// ```
  /// use vibe_core::manifest::{MountNameError, check_mount_name};
  /// assert_eq!(check_mount_name("Boot"), Err(MountNameError::Grammar));
  /// assert_eq!(check_mount_name("boot"), Err(MountNameError::Reserved));
  /// ```
  #[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-079#MOUNT-NAME")]
  pub enum MountNameError {
      /// The name breaks `[a-z][a-z0-9-]*`.
      #[error(
          "violates REQ spec://org.vibevm.core/vibevm/common/PROP-079#MOUNT-NAME ; fix: write the mount as a lowercase ASCII letter followed by lowercase ASCII letters, digits and `-`"
      )]
      Grammar,
      /// The name is one of [`RESERVED_MOUNT_NAMES`].
      #[error(
          "violates REQ spec://org.vibevm.core/vibevm/common/PROP-079#MOUNT-NAME ; fix: choose a mount other than boot, changes, common, modules, flows, skills and examples"
      )]
      Reserved,
  }

  /// Check a mount name: `[a-z][a-z0-9-]*` and none of [`RESERVED_MOUNT_NAMES`].
  ///
  /// ```
  /// use vibe_core::manifest::{MountNameError, check_mount_name};
  /// assert_eq!(check_mount_name("openspec"), Ok(()));
  /// assert_eq!(check_mount_name("Open_Spec"), Err(MountNameError::Grammar));
  /// assert_eq!(check_mount_name("common"), Err(MountNameError::Reserved));
  /// ```
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-079#MOUNT-NAME")]
  pub fn check_mount_name(mount: &str) -> Result<(), MountNameError> {
      if !is_lower_word(mount) {
          return Err(MountNameError::Grammar);
      }
      if RESERVED_MOUNT_NAMES.contains(&mount) {
          return Err(MountNameError::Reserved);
      }
      Ok(())
  }

  /// The mount directory of a dialect row, `<specs root>/<mount>`, `/`-separated.
  ///
  /// ```
  /// assert_eq!(vibe_core::manifest::mount_directory("openspec"), "vibevm/vibespecs/openspec");
  /// ```
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#MOUNT-IS-NOT-A-SOURCE")]
  pub fn mount_directory(mount: &str) -> String {
      crate::machine_json_path(&layout::current_specs_root().join(mount))
  }

  /// `[a-z][a-z0-9-]*`, the word grammar a dialect name and a mount name share.
  pub(super) fn is_lower_word(text: &str) -> bool {
      let mut bytes = text.bytes();
      bytes.next().is_some_and(|first| first.is_ascii_lowercase())
          && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
  }
  ````
  Rule 5 of `dialect_source` uses `mount::is_lower_word`; there is no other copy of the grammar.
- `declared_sources` becomes: deserialize the `Vec<SourceDescriptor>`, then `check_dialect_rows(&rows).map_err(serde::de::Error::custom)?`, then `Ok(Some(rows))`; it gains `#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#MOUNTS-ARE-UNIQUE")]`. New private `fn check_dialect_rows(rows: &[SourceDescriptor]) -> Result<(), String>` runs two passes. Pass 1 (MOUNTS-ARE-UNIQUE): for each dialect row at index `second`, the first earlier dialect row with the same `mount` at index `first` refuses with `` source rows {first} and {second} name the same mount `{mount}` `` (identical rows are refused too). Pass 2 (MOUNT-IS-NOT-A-SOURCE rule 1): for each dialect row in list order and its `directory = mount_directory(&mount)`, every row in list order (dialect rows included) whose `selector().path()` equals `directory` or starts with `directory` followed by `/` refuses with `` source path `{path}` lies inside `{directory}`, the lowered tree of the dialect row with mount `{mount}` ``.
- `crates/vibe-core/src/manifest/mod.rs`: the `pub use source_descriptor::{...}` list gains `DialectSource`, `MountNameError`, `RESERVED_MOUNT_NAMES`, `check_mount_name`, `mount_directory`.
- Hidden prerequisite in another crate: `crates/vibe-facts/src/scan/declared.rs` matches `interpretation` exhaustively. Its arm `SourceInterpretation::Opaque | SourceInterpretation::XmlData => {` becomes `SourceInterpretation::Opaque | SourceInterpretation::XmlData | SourceInterpretation::Dialect => {` (a dialect descriptor is never selected after POLY-DIALECT-ROW-2; until then it reads as raw bytes). No other exhaustive match on `SourceInterpretation` exists in the workspace (the other matches end in `_ =>`).
- Messages of the String refusals carry no `spec://` prefix: PROP-081 fixes them verbatim. `MountNameError` is a thiserror enum in a gated crate, so it has the `#[spec]` edge and `spec://` messages above.
- Gates the focused check does not run: `vibe-core` is in `gated` and in `gated_pub_doctest` of `conform.toml`, so `DialectSource` and `MountNameError` carry the compiled doctests given above; no `unwrap` or `expect` in production code (tests may); every new public item has a `#[spec]` edge and `mount.rs` starts with its `specmark::scope!`. File budget 600 lines: `mod.rs` has 349 lines and ends near 460; `mount.rs` near 80; `dialect_tests.rs` near 170. Run `cargo test -p vibe-core --doc manifest` for the doctests, `cargo fmt --all` (the `declared.rs` arm will wrap), `cargo clippy -p vibe-core -p vibe-facts --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead, never by the executor.

**Tests and steps.**
1. Create `mount.rs` as given; in `mod.rs` add `mod mount;` and `pub use mount::{MountNameError, RESERVED_MOUNT_NAMES, check_mount_name, mount_directory};`, the `Dialect` variant, `DialectSource`, the field, the method, the wire fields, the `From` change, `dialect_source`, the path-check change, the new pair arm, `check_dialect_rows` and the new `declared_sources`; add `#[cfg(test)] mod dialect_tests;` beside the existing `#[cfg(test)] mod tests;`.
2. Extend the re-export list in `crates/vibe-core/src/manifest/mod.rs`; change the one arm in `crates/vibe-facts/src/scan/declared.rs`.
3. Create `crates/vibe-core/src/manifest/source_descriptor/dialect_tests.rs` exactly:
   ```rust
   //! Dialect source rows (PROP-081 §1): the fields, the refusals and the mount checks.

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-ROW-FIELD-RULES");

   use super::*;
   use serde_json::{Value, json};

   /// The valid dialect row with `changes` applied: a `null` change removes the key.
   fn row(changes: Value) -> Value {
       let mut value = json!({
           "directory": "openspec", "media": "text/markdown", "interpretation": "dialect",
           "role": "spec", "loading": "scan",
           "dialect": "openspec", "edition": "2.2", "mount": "openspec"
       });
       if let (Some(base), Some(changes)) = (value.as_object_mut(), changes.as_object()) {
           for (key, change) in changes {
               if change.is_null() {
                   base.remove(key);
               } else {
                   base.insert(key.clone(), change.clone());
               }
           }
       }
       value
   }

   fn refusal(value: Value) -> String {
       serde_json::from_value::<SourceDescriptor>(value)
           .unwrap_err()
           .to_string()
   }

   const PACKAGE: &str = "name = 'demo'\ngroup = 'org.example'\nkind = 'flow'\nversion = '1.1.0'\n";

   fn dialect_toml(directory: &str, mount: &str) -> String {
       format!(
           "[[sources]]\ndirectory = '{directory}'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '2.2'\nmount = '{mount}'\n"
       )
   }

   #[test]
   fn a_dialect_row_parses_and_writes_its_eight_keys_in_order() {
       let descriptor: SourceDescriptor = serde_json::from_value(row(json!({}))).unwrap();
       assert_eq!(descriptor.interpretation(), SourceInterpretation::Dialect);
       assert_eq!(
           descriptor.dialect(),
           Some(&DialectSource {
               dialect: "openspec".into(),
               edition: "2.2".into(),
               mount: "openspec".into(),
           })
       );
       assert_eq!(
           serde_json::to_string(&descriptor).unwrap(),
           r#"{"directory":"openspec","media":"text/markdown","interpretation":"dialect","role":"spec","loading":"scan","dialect":"openspec","edition":"2.2","mount":"openspec"}"#
       );
       let native: SourceDescriptor = serde_json::from_value(json!({
           "directory": "docs", "media": "text/markdown", "interpretation": "vibe-spec",
           "role": "spec", "loading": "scan"
       }))
       .unwrap();
       assert_eq!(native.dialect(), None);
       assert!(!serde_json::to_string(&native).unwrap().contains("mount"));
   }

   #[test]
   fn only_a_dialect_row_may_name_the_manifest_root() {
       let root: SourceDescriptor = serde_json::from_value(row(json!({"directory": "."}))).unwrap();
       assert_eq!(root.selector(), &SourceSelector::Directory(".".into()));
       assert_eq!(
           refusal(json!({
               "directory": ".", "media": "text/markdown", "interpretation": "vibe-spec",
               "role": "spec", "loading": "scan"
           })),
           "source path `.`: it carries a `.` or `..` segment"
       );
   }

   #[test]
   fn every_wrong_dialect_row_is_refused_with_its_exact_message() {
       let pair = "source media, interpretation and role are incompatible";
       let cases: Vec<(Value, String)> = vec![
           (
               json!({
                   "directory": "docs", "media": "text/markdown", "interpretation": "vibe-spec",
                   "role": "spec", "loading": "scan", "mount": "docs"
               }),
               "source keys `dialect`, `edition` and `mount` belong only to interpretation `dialect`".into(),
           ),
           (
               row(json!({"mount": null})),
               "a source row with interpretation `dialect` requires `dialect`, `edition` and `mount`".into(),
           ),
           (
               row(json!({"directory": null, "file": "openspec/spec.md"})),
               "a source row with interpretation `dialect` selects a `directory`, never a `file`".into(),
           ),
           (
               row(json!({"loading": "explicit"})),
               "a source row with interpretation `dialect` requires loading `scan`".into(),
           ),
           (
               row(json!({"dialect": "native"})),
               "source `dialect` must match [a-z][a-z0-9-]* and must not be `native`, got `native`".into(),
           ),
           (
               row(json!({"dialect": "Open"})),
               "source `dialect` must match [a-z][a-z0-9-]* and must not be `native`, got `Open`".into(),
           ),
           (
               row(json!({"edition": "2."})),
               "source `edition` must be decimal numbers joined by `.` such as `2.2`, got `2.`".into(),
           ),
           (
               row(json!({"edition": "v2"})),
               "source `edition` must be decimal numbers joined by `.` such as `2.2`, got `v2`".into(),
           ),
           (
               row(json!({"mount": "Open"})),
               "source `mount` must match [a-z][a-z0-9-]* and must not be boot, changes, common, modules, flows, skills or examples, got `Open`".into(),
           ),
           (
               row(json!({"mount": "common"})),
               "source `mount` must match [a-z][a-z0-9-]* and must not be boot, changes, common, modules, flows, skills or examples, got `common`".into(),
           ),
           (row(json!({"role": "documentation"})), pair.into()),
           (row(json!({"media": "application/xml"})), pair.into()),
       ];
       for (value, message) in cases {
           assert_eq!(refusal(value.clone()), message, "{value}");
       }
   }

   #[test]
   fn check_mount_name_accepts_lowercase_words_and_refuses_the_rest() {
       for good in ["openspec", "speckit", "a", "spec-kit-2"] {
           assert_eq!(check_mount_name(good), Ok(()), "{good}");
       }
       for bad in ["", "Open_Spec", "1abc", "-a", "open spec", "Boot"] {
           assert_eq!(check_mount_name(bad), Err(MountNameError::Grammar), "{bad:?}");
       }
       for reserved in RESERVED_MOUNT_NAMES {
           assert_eq!(check_mount_name(reserved), Err(MountNameError::Reserved), "{reserved}");
       }
       assert_eq!(
           RESERVED_MOUNT_NAMES,
           ["boot", "changes", "common", "modules", "flows", "skills", "examples"]
       );
       assert_eq!(mount_directory("openspec"), "vibevm/vibespecs/openspec");
       assert!(MountNameError::Reserved.to_string().starts_with(
           "violates REQ spec://org.vibevm.core/vibevm/common/PROP-079#MOUNT-NAME ; fix: "
       ));
   }

   #[test]
   fn two_dialect_rows_of_one_manifest_never_share_a_mount() {
       let same = "source rows 0 and 1 name the same mount `specs`";
       let package = format!("{PACKAGE}{}{}", dialect_toml("openspec", "specs"), dialect_toml("other", "specs"));
       let error = toml::from_str::<PackageMeta>(&package).unwrap_err().to_string();
       assert!(error.contains(same), "{error}");
       let identical = format!("{PACKAGE}{}{}", dialect_toml("openspec", "specs"), dialect_toml("openspec", "specs"));
       let error = toml::from_str::<PackageMeta>(&identical).unwrap_err().to_string();
       assert!(error.contains(same), "{error}");
       let project = format!("name = 'demo'\nversion = '1.0.0'\n{}{}", dialect_toml("a", "one"), dialect_toml("b", "one"));
       let error = toml::from_str::<crate::manifest::ProjectSection>(&project).unwrap_err().to_string();
       assert!(error.contains("source rows 0 and 1 name the same mount `one`"), "{error}");
       let distinct = format!("{PACKAGE}{}{}", dialect_toml("openspec", "openspec"), dialect_toml(".", "speckit"));
       let parsed: PackageMeta = toml::from_str(&distinct).unwrap();
       assert_eq!(parsed.sources.as_ref().map(Vec::len), Some(2));
   }

   #[test]
   fn no_row_may_lie_inside_the_mount_directory_of_a_dialect_row() {
       let inside = format!(
           "{PACKAGE}{}[[sources]]\nfile = 'vibevm/vibespecs/openspec/x.xml'\nmedia = 'application/xml'\ninterpretation = 'vibe-spec'\nrole = 'spec'\nloading = 'scan'\n",
           dialect_toml("openspec", "openspec")
       );
       let error = toml::from_str::<PackageMeta>(&inside).unwrap_err().to_string();
       assert!(
           error.contains("source path `vibevm/vibespecs/openspec/x.xml` lies inside `vibevm/vibespecs/openspec`, the lowered tree of the dialect row with mount `openspec`"),
           "{error}"
       );
       let itself = format!("{PACKAGE}{}", dialect_toml("vibevm/vibespecs/openspec", "openspec"));
       let error = toml::from_str::<PackageMeta>(&itself).unwrap_err().to_string();
       assert!(
           error.contains("source path `vibevm/vibespecs/openspec` lies inside `vibevm/vibespecs/openspec`"),
           "{error}"
       );
       let around = format!(
           "{PACKAGE}{}[[sources]]\ndirectory = 'vibevm/vibespecs'\nmedia = 'application/xml'\ninterpretation = 'vibe-spec'\nrole = 'spec'\nloading = 'scan'\n",
           dialect_toml("openspec", "openspec")
       );
       assert!(toml::from_str::<PackageMeta>(&around).is_ok());
   }
   ```
4. Run the check (6 passed), then `cargo test -p vibe-core --lib source_descriptor` (the existing tests stay green), `cargo test -p vibe-core --doc manifest`, `cargo fmt --all`, `cargo clippy -p vibe-core -p vibe-facts --all-targets -- -D warnings`.
5. In `vibevm/vibespecs/common/PROP-072-boot-observability.xml` replace the text `Broader filesystem alias qualification remains separate.</SOURCE-DESCRIPTOR-GRAMMAR>` (it occurs once) with:
   ```
   Broader filesystem alias qualification remains separate. A sixth interpretation, `dialect`, admits only a `directory` row with media `text/markdown`, role `spec` and loading `scan`, requires the three further fields `dialect`, `edition` and `mount`, which every other interpretation refuses, and alone may name the manifest's own root as `directory = "."`; such a row declares a directory to lower and classifies no file (PROP-081#DIALECT-SOURCE-ROW).</SOURCE-DESCRIPTOR-GRAMMAR>
   ```
6. Status edits, each opening tag occurs once and changes only `spec/done` to `impl/done`: in PROP-081 `<DIALECT-ROW-TYPES fact="true" status="spec/done">`, `<DIALECT-ROW-FIELD-RULES fact="true" status="spec/done">`, `<MOUNTS-ARE-UNIQUE fact="true" status="spec/done">`, `<AMEND-PROP-072-SOURCE-DESCRIPTOR-GRAMMAR fact="true" status="spec/done">`; in PROP-079 `<MOUNT-NAME fact="true" status="spec/done">` and `<MOUNT-IS-UNIQUE-IN-A-MANIFEST fact="true" status="spec/done">`. Change no other byte. Commit the Write list together.

**Not in this entry.** `select_source_rows` skipping dialect rows and the explicit-policy opt-in (POLY-DIALECT-ROW-2 and -3); consulting the recipe registry from `vibe-core` (it never does: an unknown edition is refused where it is lowered); a `dialect_rows` helper; any walk, lowering or command.

Entries that write `crates/vibe-core/src/manifest/source_descriptor/mod.rs`, `crates/vibe-core/src/manifest/mod.rs`, `crates/vibe-facts/src/scan/declared.rs`, `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`, `vibevm/vibespecs/common/PROP-079-dialect-names-and-addresses.xml` or `vibevm/vibespecs/common/PROP-072-boot-observability.xml` run one after another.
