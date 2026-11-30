# POLY-WRITEBACK-PINS-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_core::manifest::change::ChangePins::render` writes a `vibe-change.toml` in the canonical form of PROP-082 PIN-COMMAND-FOR-OPENSPEC (`schema`, `recipe`, then one `[[pin]]` table per pin sorted by capability, class word and key, `\` and `"` escaped, one LF at the end), so the corpus file `formats/corpora/change-pins/e1/valid/representative.toml` renders back byte for byte whatever the order of its pins.

**Write.** `crates/vibe-core/src/manifest/change/pins.rs`, `crates/vibe-core/src/manifest/change/pins_render_cases.rs` (new), `crates/vibe-core/src/manifest/change/mod.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-core --lib manifest::change::pins_render_cases`

**Depends on.** POLY-OPENSPEC-CHANGE

**Read first.**
- `crates/vibe-core/src/manifest/change/pins.rs` (exists once POLY-OPENSPEC-CHANGE is done): `ChangePins { recipe, pins }`, `Pin { capability, class, key, base }`, `ChangePins::parse_str`, its `use` lines.
- `crates/vibe-core/src/manifest/change/delta.rs` (POLY-OVERLAY-DELTA): `OperationClass::as_str` (`add`, `replace`, `retext`, `remove`, `rename`, `move`), `BasePin::as_wire` (`Digest(d)` gives `Some(d)`, `Absent` gives `Some("absent")`, `Unpinned` gives `None`).
- `crates/vibe-core/src/manifest/change/mod.rs`: the `mod pins;`, `pub use pins::{..};` and `#[cfg(test)] mod pins_cases;` lines.
- `formats/corpora/change-pins/e1/valid/representative.toml` (POLY-OPENSPEC-CHANGE): two pins, `notifications` before `session`, already in canonical form.
- `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` section `<pins>`: PINS-FILE, PIN-COMMAND-FOR-OPENSPEC.

**Spec.** In part `spec://org.vibevm.core/vibevm/common/PROP-082#PIN-COMMAND-FOR-OPENSPEC` (the canonical form) and `spec://org.vibevm.core/vibevm/common/PROP-082#PINS-FILE` (the writer). No status changes in this entry: the command is POLY-WRITEBACK-PINS-3, and PINS-FILE also states the archive move (POLY-WRITEBACK-APPLY).

**Decisions already made.**
- The check before and after the work: no test module `pins_render_cases` exists today, so the filter matches nothing and the wrapper exits 1. After the work one test runs and passes.
- A pin whose `base` is `BasePin::Unpinned` is not written (the reader never gives one; the command builds pins only for operations that have a value). Pins are sorted by `(capability, class.as_str(), key)` compared as byte strings. A string is written as `"` + the value with every `\` replaced by `\\` and then every `"` replaced by `\"` + `"`; no other character is escaped, because a value never holds a control character (the reader of the recipe gives no operation for such a key).
- Add to `pins.rs`, after the `impl ChangePins` block that holds `parse_str` (or inside it, after `parse_str`), exactly:
  ```rust
  impl ChangePins {
      /// The canonical text of `vibe-change.toml` (PROP-082 PIN-COMMAND-FOR-OPENSPEC):
      /// `schema`, then `recipe`, then one `[[pin]]` table per pin, sorted by
      /// capability, class and key in byte order, each after one empty line,
      /// with its keys in the order `capability`, `class`, `key`, `base`; LF
      /// line endings and one LF at the end. A pin whose base is `Unpinned`
      /// is not written.
      ///
      /// ```
      /// use vibe_core::manifest::change::*;
      /// let pins = ChangePins {
      ///     recipe: "openspec/2.2#1".into(),
      ///     pins: vec![Pin {
      ///         capability: "session".into(),
      ///         class: OperationClass::Add,
      ///         key: "Remember me".into(),
      ///         base: BasePin::Absent,
      ///     }],
      /// };
      /// assert_eq!(
      ///     pins.render(),
      ///     "schema = 1\nrecipe = \"openspec/2.2#1\"\n\n[[pin]]\ncapability = \"session\"\nclass = \"add\"\nkey = \"Remember me\"\nbase = \"absent\"\n"
      /// );
      /// ```
      #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#PIN-COMMAND-FOR-OPENSPEC")]
      pub fn render(&self) -> String {
          let mut pins: Vec<(&Pin, &str)> = self
              .pins
              .iter()
              .filter_map(|pin| pin.base.as_wire().map(|base| (pin, base)))
              .collect();
          pins.sort_by(|(a, _), (b, _)| {
              (a.capability.as_str(), a.class.as_str(), a.key.as_str())
                  .cmp(&(b.capability.as_str(), b.class.as_str(), b.key.as_str()))
          });
          let mut text = format!("schema = 1\nrecipe = {}\n", quoted(&self.recipe));
          for (pin, base) in pins {
              text.push_str(&format!(
                  "\n[[pin]]\ncapability = {}\nclass = {}\nkey = {}\nbase = {}\n",
                  quoted(&pin.capability),
                  quoted(pin.class.as_str()),
                  quoted(&pin.key),
                  quoted(base)
              ));
          }
          text
      }
  }

  /// A TOML basic string: `\` written as `\\` and `"` written as `\"`.
  fn quoted(value: &str) -> String {
      format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
  }
  ```
- `mod.rs` gains `#[cfg(test)]` and `mod pins_render_cases;` after the `mod pins_cases;` line.
- Gates: `vibe-core` is gated and in `gated_pub_doctest`: no `unwrap` or `expect` in production code; no new public type, and the new method carries the doctest above. File budget 600: `pins.rs` grows by about 50 lines (`wc -l` before finishing); `mod.rs` grows by 2. Run `cargo test -p vibe-core --doc render`, `cargo fmt -p vibe-core` and `cargo clippy -p vibe-core --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Add `render` and `quoted` to `pins.rs` and the two lines to `mod.rs`.
2. Create `crates/vibe-core/src/manifest/change/pins_render_cases.rs` exactly:
   ```rust
   //! The canonical form of vibe-change.toml (PROP-082 PIN-COMMAND-FOR-OPENSPEC).

   use super::*;

   const PINS: &str = include_str!(concat!(
       env!("CARGO_MANIFEST_DIR"),
       "/../../formats/corpora/change-pins/e1/valid/representative.toml"
   ));

   fn digest(c: char) -> String {
       format!("sha256:{}", c.to_string().repeat(64))
   }

   #[test]
   #[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#PIN-COMMAND-FOR-OPENSPEC")]
   fn the_canonical_form_sorts_pins_and_escapes_strings() {
       let parsed = ChangePins::parse_str(PINS).unwrap();
       assert_eq!(parsed.render(), PINS);
       let mut shuffled = parsed.clone();
       shuffled.pins.reverse();
       shuffled.pins.push(Pin {
           capability: "a".into(),
           class: OperationClass::Remove,
           key: "Gone".into(),
           base: BasePin::Unpinned,
       });
       assert_eq!(shuffled.render(), PINS);
       let pins = ChangePins {
           recipe: "openspec/2.2#1".into(),
           pins: vec![
               Pin { capability: "session".into(), class: OperationClass::Replace, key: "Idle timeout".into(), base: BasePin::Digest(digest('b')) },
               Pin { capability: "session".into(), class: OperationClass::Remove, key: "Say \"hi\" \\ bye".into(), base: BasePin::Digest(digest('c')) },
               Pin { capability: "session".into(), class: OperationClass::Add, key: "Remember me".into(), base: BasePin::Absent },
           ],
       };
       let text = pins.render();
       assert_eq!(
           text,
           format!(
               "schema = 1\nrecipe = \"openspec/2.2#1\"\n\n[[pin]]\ncapability = \"session\"\nclass = \"add\"\nkey = \"Remember me\"\nbase = \"absent\"\n\n[[pin]]\ncapability = \"session\"\nclass = \"remove\"\nkey = \"Say \\\"hi\\\" \\\\ bye\"\nbase = \"{}\"\n\n[[pin]]\ncapability = \"session\"\nclass = \"replace\"\nkey = \"Idle timeout\"\nbase = \"{}\"\n",
               digest('c'),
               digest('b')
           )
       );
       let back = ChangePins::parse_str(&text).unwrap();
       assert_eq!(back.pins.len(), 3);
       assert_eq!(back.pins[1].key, "Say \"hi\" \\ bye");
       assert_eq!(back.render(), text);
   }
   ```
3. Run the check (1 passed), then `cargo test -p vibe-core --doc render`, `cargo fmt -p vibe-core` and `cargo clippy -p vibe-core --all-targets -- -D warnings`. Commit the Write list together.

**Not in this entry.** Computing pin values or writing the file to disk (POLY-WRITEBACK-PINS-2 and -3), any change to `parse_str` or to the corpus files, a JTD schema, and a writer for `delta.toml`.

Entries that write `crates/vibe-core/src/manifest/change/pins.rs` or `crates/vibe-core/src/manifest/change/mod.rs` run one after another.
