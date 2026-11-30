# POLY-MODEL-ENGINE-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** The specmap engine's XML reader (`core_ai_native_specmap::xmlspec::parse_units`) accepts `kind`, `key` and `label` on a section and a `<relates verb=".." ref=".."/>` child of a section, and gives exactly the units and warnings it gives for the same document without them, instead of dropping the document with an `xml-dialect` warning.

**Write.** The authored engine and the six v1.0.13 vendored copies that `cargo xtask sync-engines` rewrites (never edited by hand):
- `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/xmlspec.rs`
- `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/xmlspec/doc.rs`
- `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/xmlspec/model_tests.rs` (new)
- `vibevm/vibepacks/org.vibevm.ai-native/*/v1.0.13/crates/vendor/core-ai-native-specmap/src/xmlspec.rs`
- `vibevm/vibepacks/org.vibevm.ai-native/*/v1.0.13/crates/vendor/core-ai-native-specmap/src/xmlspec/doc.rs`
- `vibevm/vibepacks/org.vibevm.ai-native/*/v1.0.13/crates/vendor/core-ai-native-specmap/src/xmlspec/model_tests.rs` (new)
- `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`

**Check.** `bash tools/cargo-test-ran.sh --manifest-path vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/v1.0.13/Cargo.toml -p core-ai-native-specmap --lib xmlspec::model_tests::`

**Depends on.** POLY-MODEL-ENGINE-1 (`sync-engines.toml` names the v1.0.13 slots and `cargo xtask sync-engines --check` exits 0)

**Read first.**
- `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/xmlspec/doc.rs`: `fn section` (the two `only_attrs` calls, the child loop with `"status" if first`, the named-section arm, the `other =>` error arm)
- `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/xmlspec/reader.rs`: `Parser { evs, poss, i }`, `Ev`, `Violation::at`, `only_attrs`, `attr`
- `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/xmlspec.rs`: `parse_units`, `parse_units_with` (a reader `Violation` becomes one `xml-dialect` warning and no units), the `#[cfg(test)] mod td_tests;` registrations at the end
- `vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/crates/core-ai-native-specmap/src/xmlspec/td_tests.rs`: the test file shape (`use super::*;`, `NS`, `fmt_warnings`)
- `sync-engines.toml` (repository root): the first `[[sync]]` set (source `core-ai-native/v1.0.13/crates`, the crate `core-ai-native-specmap`), as POLY-MODEL-ENGINE-1 left it
- `xtask/src/sync_engines.rs`: `mirror_crate` (writes only differing files, removes extras), `run_sync_engines` (the `--check` summary line)
- `vibevm/vibepacks/org.vibevm.ai-native/rust-ai-native-lang/v1.0.13/Cargo.toml`: the comment "Never edit them here — the fix surface is the authored copy in core-ai-native", and the member `crates/vendor/core-ai-native-specmap`

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-078#ENGINE-TOLERANCE. Status: ENGINE-TOLERANCE becomes impl/done in this entry.

**Decisions already made.**
- The fix surface is the authored copy under `core-ai-native/v1.0.13/`. The root `Cargo.toml` builds the vendored copy `rust-ai-native-lang/v1.0.13/crates/vendor/core-ai-native-specmap` (since commit `0f21b5526`). Six v1.0.13 packages carry a vendored copy under `crates/vendor/`: `rust-ai-native-lang`, `typescript-ai-native-lang`, `go-ai-native-lang`, `rust-ai-native-mcp`, `typescript-ai-native-mcp`, `go-ai-native-mcp`. They are written only by `cargo xtask sync-engines` (`xtask/src/sync_engines.rs`, driven by the root `sync-engines.toml`, which names the v1.0.13 slots since POLY-MODEL-ENGINE-1); a vendored file is never edited or copied by hand. No v1.0.12 directory, nothing under `vibevm/vibedeps/` and not `sync-engines.toml` is edited here.
- The engine accepts and ignores: `kind`, `key`, `label` are added to both section allow-lists and their values are not read; a `relates` child (recognised only when it has no `title` attribute, the same discriminator vibe-specdoc uses) is consumed and mints nothing. The engine checks only the shape it needs to stay closed: `relates` may carry only `verb` and `ref`, and it has no content (`a <relates> element has no content`, the vibe-specdoc wording). It does not check verb values or refs, and it does not map `kind` to its own unit kind.
- `relates` at document level keeps the existing refusal; the engine does not track the "relates before blocks" placement rule, which is vibe-specdoc's.
- The new test file follows the engine's own test-file convention (no `specmark::scope!` line, as `td_tests.rs`), and the engine code gains no `#[spec]` edge to an `org.vibevm.core` address: the engine package's specmap would see it as a dangling reference.
- The check builds the `rust-ai-native-lang` v1.0.13 workspace (its own `target/`, ignored by git), so it sees the change only after the sync of step 4. If a cargo run rewrites the tracked `Cargo.lock` of `rust-ai-native-lang/v1.0.13` or `core-ai-native/v1.0.13`, the executor does not commit that file.
- After this entry is merged, the lead runs `vibe reinstall` on the main tree so the dependency copies under `vibevm/vibedeps/` follow the package source (`PLAN.md`, lead steps).
- Gates: the engine package's own `conform.toml` budget is 600 lines per file; `doc.rs` is 309 lines (adds about 20), `xmlspec.rs` 432 (adds 2). `core-ai-native-specmap` is not in that package's `gated` list. Run `cargo fmt` on the authored crate before the sync, so the vendored copies receive formatted bytes.

**Tests and steps.**
1. In the authored `xmlspec/doc.rs` `fn section`, replace `only_attrs(attrs, &["id", "title"], "section", at)?;` with `only_attrs(attrs, &["id", "title", "kind", "key", "label"], "section", at)?;` and `only_attrs(attrs, &["title"], element_name, at)?;` with `only_attrs(attrs, &["title", "kind", "key", "label"], element_name, at)?;`.
2. In the same function's child loop, directly before the arm `other if anchor_is_elementable(other) && attrs.iter().any(|(name, _)| name == "title") =>`, insert:
   ```rust
               "relates" if attr(&attrs, "title").is_none() => {
                   // A relation between units (vibevm PROP-078) is read by
                   // vibe-specdoc; the engine accepts the element and mints
                   // nothing from it.
                   only_attrs(&attrs, &["verb", "ref"], "relates", at)?;
                   if !was_empty {
                       match p.evs.get(p.i) {
                           Some(Ev::End(n)) if n == "relates" => p.i += 1,
                           Some(_) => {
                               return Err(Violation::at(
                                   p.poss[p.i],
                                   "a <relates> element has no content",
                               ));
                           }
                           None => {
                               return Err(Violation::at(
                                   0,
                                   "unexpected end of input — <relates> never closed",
                               ));
                           }
                       }
                   }
               }
   ```
3. In the authored `xmlspec.rs` add `#[cfg(test)]` and `mod model_tests;` next to `mod td_tests;`. Create the authored `xmlspec/model_tests.rs`:
   ```rust
   //! The PROP-078 unit model is invisible to the engine: kind, key and
   //! label attributes and relates elements change no unit and no warning.

   use super::*;

   const NS: &str = "project";

   const WITH_MODEL: &str = concat!(
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <title id=\"session\">Session</title>\n",
       "  <Idle_timeout title=\"Idle timeout\" kind=\"req\" key=\"Idle timeout\">\n",
       "    <relates verb=\"refines\" ref=\"spec://org.acme/policy/common/SESSION#IDLE-LIMIT\"/>\n",
       "    <p>The system SHALL end a session after 15 minutes without activity.</p>\n",
       "    <section id=\"Idle_timeout-s-Active_session_is_kept\" title=\"Active session is kept\" kind=\"scenario\" key=\"Active session is kept\" label=\"openspec:scenario\">\n",
       "      <p><KEPT fact=\"true\" status=\"spec/done\">WHEN a request arrives within 15 minutes THEN the session stays open.</KEPT></p>\n",
       "    </section>\n",
       "  </Idle_timeout>\n",
       "</spec>\n",
   );

   /// `WITH_MODEL` without the model; the `relates` line is kept as an
   /// empty line so every element stays on the same native line.
   const WITHOUT_MODEL: &str = concat!(
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <title id=\"session\">Session</title>\n",
       "  <Idle_timeout title=\"Idle timeout\">\n",
       "\n",
       "    <p>The system SHALL end a session after 15 minutes without activity.</p>\n",
       "    <section id=\"Idle_timeout-s-Active_session_is_kept\" title=\"Active session is kept\">\n",
       "      <p><KEPT fact=\"true\" status=\"spec/done\">WHEN a request arrives within 15 minutes THEN the session stays open.</KEPT></p>\n",
       "    </section>\n",
       "  </Idle_timeout>\n",
       "</spec>\n",
   );

   const WITH_CONTENT: &str = concat!(
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <section id=\"s\" title=\"S\">\n",
       "    <relates verb=\"refines\" ref=\"spec://a/b/c#d\">text</relates>\n",
       "  </section>\n",
       "</spec>\n",
   );

   #[test]
   fn kinded_sections_and_relates_mint_the_same_units_and_warnings() {
       let (units, warnings) = parse_units("spec/demo/SESSION.xml", WITH_MODEL, NS);
       let (plain_units, plain_warnings) = parse_units("spec/demo/SESSION.xml", WITHOUT_MODEL, NS);
       assert!(warnings.is_empty(), "{}", serde_json::to_string(&warnings).unwrap());
       assert_eq!(units.len(), 4);
       assert_eq!(
           serde_json::to_value(&units).unwrap(),
           serde_json::to_value(&plain_units).unwrap()
       );
       assert_eq!(
           serde_json::to_value(&warnings).unwrap(),
           serde_json::to_value(&plain_warnings).unwrap()
       );
   }

   #[test]
   fn a_relates_element_with_content_drops_the_document_loudly() {
       let (units, warnings) = parse_units("spec/demo/S.xml", WITH_CONTENT, NS);
       assert!(units.is_empty());
       assert_eq!(warnings.len(), 1);
       assert_eq!(warnings[0].code, "xml-dialect");
       assert!(warnings[0].message.contains("a <relates> element has no content"));
   }
   ```
4. Run `cargo fmt --manifest-path vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/Cargo.toml -p core-ai-native-specmap`. Then run `cargo xtask sync-engines` from the repository root. It writes the three authored files `src/xmlspec.rs`, `src/xmlspec/doc.rs` and `src/xmlspec/model_tests.rs` into each of the six vendored copies (18 file operations on a first run) and nothing else. Then run `cargo xtask sync-engines --check`; its last line must be exactly:
   ```
   sync-engines --check: every vendored crate matches its authored source (51 pair(s) across 9 sync set(s)); 12 vendored engine dir(s) under vibevm/vibepacks/org.vibevm.ai-native/ accounted for (6 sync targets, 6 recorded frozen slots).
   ```
   `git status --short` then lists only paths of this entry's Write area, plus at most a rewritten package `Cargo.lock`, which is not committed.
5. In `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` change `<ENGINE-TOLERANCE fact="true" status="spec/done">` to `<ENGINE-TOLERANCE fact="true" status="impl/done">`. Run the check, then `cargo test --manifest-path vibevm/vibepacks/org.vibevm.ai-native/core-ai-native/v1.0.13/Cargo.toml -p core-ai-native-specmap --lib xmlspec::` (the authored copy's existing XML tests must pass) and `cargo check -p vibe-cli` from the repository root (the root workspace still builds against the vendored copy).

**Not in this entry.** Mapping the `kind` attribute to the engine's own unit kind (PROP-078 `KIND-LINE-RELATION-OPEN` leaves it undecided), editing or copying a vendored file by hand, any change to `sync-engines.toml` (POLY-MODEL-ENGINE-1), to v1.0.12 directories, to `xtask/src/sync_engines.rs`, to `vibevm/vibedeps/` or to the engine package's own specs, and running `vibe reinstall` (a lead step).

Entries that write `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`, `sync-engines.toml` or a vendored copy under `vibevm/vibepacks/org.vibevm.ai-native/*/v1.0.13/crates/vendor/` run one after another.
