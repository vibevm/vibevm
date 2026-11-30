# POLY-DIALECT-SLOT-3

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_workspace::vibedeps::lowered_trees_are_current(slot)` is true for a slot without `vibe.toml` or without a dialect row and for a slot whose every dialect row has a parsing `<mount directory>/LOWERED.toml` naming this vibe's recipe id, `vibe_specdoc::CONVERTER_RECIPE` and the row's `directory`, and false otherwise (also for an unparsable `vibe.toml` and an edition no recipe reads); `format_is_current` returns false for every spec format when it is false, so the next install materialises such a slot again.

**Write.** `crates/vibe-workspace/src/vibedeps/derived/dialect.rs`, `crates/vibe-workspace/src/vibedeps/derived.rs`, `crates/vibe-workspace/src/vibedeps.rs`, `crates/vibe-workspace/src/vibedeps/tests_dialect.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workspace --lib vibedeps::tests_dialect::currency_`

**Depends on.** POLY-DIALECT-SLOT-2

**Read first.**
- `crates/vibe-workspace/src/vibedeps/derived/dialect.rs` (POLY-DIALECT-SLOT-1) and `src/vibedeps/tests_dialect.rs` (POLY-DIALECT-SLOT-2: `SPEC`, `DIALECT_ROW`, `write`, `source`, `materialise`).
- `crates/vibe-workspace/src/vibedeps/derived.rs`: `format_is_current(slot: &Path, expected: SpecFormat) -> bool`, the line `pub(in crate::vibedeps) use dialect::lower_slot;` (POLY-DIALECT-SLOT-2).
- `crates/vibe-workspace/src/vibedeps.rs`: `pub use derived::{ CONVERTER_RECIPE, …, format_is_current, … };`.
- `crates/vibe-workspace/src/install.rs`: the trust decision `let format_current = present && vibedeps::format_is_current(&slot_abs, spec_format);` and `crates/vibe-install/src/plan/selection.rs`: `slots_match_spec_format` — both consult `format_is_current` and so follow this entry without an edit.
- `crates/vibe-core/src/manifest/source_descriptor/mod.rs`: `dialect_rows`; `mount.rs`: `mount_directory`.
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`: SLOT-CURRENCY.

**Spec.** In part `spec://org.vibevm.core/vibevm/common/PROP-081#SLOT-CURRENCY` (the verifier of `vibe-install` and the status edit are POLY-DIALECT-SLOT-4).

**Decisions already made.**
- The check before and after the work: the filter `vibedeps::tests_dialect::currency_` matches no test today, so the wrapper exits 1. After the work two tests run and pass.
- Append to `derived/dialect.rs`:
  ```rust
  /// Whether the lowered trees of the slot at `slot` are current for this vibe
  /// (PROP-081 #SLOT-CURRENCY): for every dialect row of the slot's `vibe.toml`
  /// the slot holds `<mount directory>/LOWERED.toml`, it parses, and its
  /// `recipe`, `converter_recipe` and `source_directory` are this vibe's recipe
  /// id, `vibe_specdoc::CONVERTER_RECIPE` and the row's `directory`. A slot
  /// without `vibe.toml`, or whose manifest has no dialect row, is current; a
  /// `vibe.toml` that does not parse is not, nor is a row no recipe reads.
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#SLOT-CURRENCY")]
  pub fn lowered_trees_are_current(slot: &Path) -> bool {
      let text = match std::fs::read_to_string(slot.join(vibe_core::manifest::Manifest::FILENAME)) {
          Ok(text) => text,
          Err(error) => return error.kind() == std::io::ErrorKind::NotFound,
      };
      let Ok(manifest) = vibe_core::manifest::Manifest::parse_str(&text) else {
          return false;
      };
      vibe_core::manifest::dialect_rows(&manifest)
          .into_iter()
          .all(|(row, source)| {
              let Some(recipe) = vibe_dialect::recipe(&source.dialect, &source.edition) else {
                  return false;
              };
              let path = slot
                  .join(mount_directory(&source.mount))
                  .join(LOWERED_MANIFEST_FILE);
              std::fs::read_to_string(path)
                  .ok()
                  .and_then(|text| LoweredManifest::parse(&text).ok())
                  .is_some_and(|tree| {
                      tree.recipe == recipe.id().to_string()
                          && tree.converter_recipe == vibe_specdoc::CONVERTER_RECIPE
                          && tree.source_directory == row.selector().path()
                  })
          })
  }
  ```
- `derived.rs`: add `pub use dialect::lowered_trees_are_current;` next to the existing `dialect` use line, and make the first statement of `format_is_current`:
  ```rust
      if !dialect::lowered_trees_are_current(slot) {
          return false;
      }
  ```
  Its doc comment gains the line `/// A slot whose lowered trees are not current (PROP-081 #SLOT-CURRENCY) is never current.` `vibedeps.rs` adds `lowered_trees_are_current` to its `pub use derived::{ … };` list, so the function is `vibe_workspace::vibedeps::lowered_trees_are_current`.
- Gates: gated crate (no `unwrap`/`expect` in production code); `derived.rs` grows to about 547 lines (budget 600), `dialect.rs` to about 240. Run `cargo test -p vibe-workspace --lib vibedeps` (the existing currency and format tests stay green: their slots have no dialect row), `cargo fmt --all`, `cargo clippy -p vibe-workspace --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Add `lowered_trees_are_current`, the re-exports and the first statement of `format_is_current`.
2. Append to `crates/vibe-workspace/src/vibedeps/tests_dialect.rs`:
   ```rust
   fn replace_in(path: &Path, from: &str, to: &str) {
       let text = fs::read_to_string(path).unwrap();
       assert!(text.contains(from), "{text}");
       fs::write(path, text.replace(from, to)).unwrap();
   }

   #[test]
   fn currency_follows_the_recipe_the_converter_and_the_directory() {
       let workspace = TempDir::new().unwrap();
       let source = source("");
       let slot = materialise(workspace.path(), source.path(), SpecFormat::Mixed).unwrap();
       let tree = slot.join("vibevm/vibespecs/openspec/LOWERED.toml");
       let current = fs::read_to_string(&tree).unwrap();
       assert!(lowered_trees_are_current(&slot));
       assert!(format_is_current(&slot, SpecFormat::Mixed));
       let converter = format!("converter_recipe = \"{}\"", vibe_specdoc::CONVERTER_RECIPE);
       for (from, to) in [
           ("recipe = \"openspec/2.2#1\"", "recipe = \"openspec/2.2#99\""),
           (converter.as_str(), "converter_recipe = \"specdoc/0\""),
           ("source_directory = \"openspec\"", "source_directory = \"other\""),
       ] {
           replace_in(&tree, from, to);
           assert!(!lowered_trees_are_current(&slot), "{to}");
           assert!(!format_is_current(&slot, SpecFormat::Mixed), "{to}");
           fs::write(&tree, &current).unwrap();
       }
       assert!(lowered_trees_are_current(&slot));
       fs::remove_file(&tree).unwrap();
       assert!(!lowered_trees_are_current(&slot));
   }

   #[test]
   fn currency_of_slots_without_a_readable_dialect_row() {
       let slot = TempDir::new().unwrap();
       assert!(lowered_trees_are_current(slot.path()));
       write(
           slot.path(),
           "vibe.toml",
           b"[package]\nname = 'plain'\ngroup = 'org.acme'\nkind = 'flow'\nversion = '1.0.0'\n",
       );
       assert!(lowered_trees_are_current(slot.path()));
       write(slot.path(), "vibe.toml", b"[broken");
       assert!(!lowered_trees_are_current(slot.path()));
       let unread = format!(
           "[package]\nname = 'x'\ngroup = 'org.acme'\nkind = 'flow'\nversion = '1.0.0'\n{}",
           DIALECT_ROW.replace("'2.2'", "'9.9'")
       );
       write(slot.path(), "vibe.toml", unread.as_bytes());
       assert!(!lowered_trees_are_current(slot.path()));
   }
   ```
3. Run the check (2 passed), then `cargo test -p vibe-workspace --lib vibedeps`, `cargo fmt --all`, `cargo clippy -p vibe-workspace --all-targets -- -D warnings`. Commit the Write list together.

**Not in this entry.** The `verify` integrity strategy of `vibe-install` (POLY-DIALECT-SLOT-4); a currency rule for the host mirror (the cell `lowered_mirror`, POLY-DIALECT-MIRROR-3); materialising again from here (the install pass already does when `format_is_current` is false).

Entries that write `crates/vibe-workspace/src/vibedeps.rs`, `crates/vibe-workspace/src/vibedeps/derived.rs`, `crates/vibe-workspace/src/vibedeps/derived/dialect.rs` or `crates/vibe-workspace/src/vibedeps/tests_dialect.rs` run one after another.
