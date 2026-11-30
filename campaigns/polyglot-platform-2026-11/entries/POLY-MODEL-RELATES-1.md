# POLY-MODEL-RELATES-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_specdoc::from_xml` reads each `<relates verb=".." ref=".."/>` child of a unit into `Section.relations` in written order, refuses a misplaced or malformed one with the PROP-078 messages, and `to_xml` writes the relations back byte for byte after the section's `<status>`; the Markdown projection of such a document equals the projection of the same document without the model.

**Write.** `crates/vibe-specdoc/src/xml_in_descent.rs`, `crates/vibe-specdoc/src/xml_support.rs`, `crates/vibe-specdoc/src/xml_out.rs`, `crates/vibe-specdoc/src/lib.rs`, `crates/vibe-specdoc/src/xml_relates_tests.rs` (new), `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-specdoc --lib xml_relates_tests::`

**Depends on.** POLY-MODEL-ATTRS-1

**Read first.**
- `crates/vibe-specdoc/src/xml_in_descent.rs`: `fn section` (the child loop: the `"status" if first` arm, `blocks`, `have_subsection`, the named-section arm, the `other =>` error arm; the `take_model_attrs` call added by POLY-MODEL-ATTRS-1)
- `crates/vibe-specdoc/src/xml_blocks.rs`: `fn status_element` (the pattern for an element that must be empty)
- `crates/vibe-specdoc/src/xml_support.rs`: `only_attrs`, `no_id_message` (added by POLY-MODEL-ATTRS-1)
- `crates/vibe-specdoc/src/xml_out.rs`: `fn section` (status emission), `empty` from `xml_out_emit.rs`
- `crates/vibe-specdoc/src/doc/unit.rs`: `Relation`, `RelationVerb` (added by POLY-MODEL-ATTRS-1)
- `crates/vibe-specdoc/src/annotated/markdown.rs`: `fn mapped_nodes` (why `relates` must not open a semantic region)
- `crates/vibe-specdoc/src/load.rs`: `project_spec_text`
- `crates/vibe-specdoc/src/xml_model_tests.rs`: test style (added by POLY-MODEL-ATTRS-1)

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-078#RELATES-ELEMENT-XML, spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-RELATIONS, spec://org.vibevm.core/vibevm/common/PROP-078#RELATION-VERBS, spec://org.vibevm.core/vibevm/common/PROP-078#MODEL-ATTRIBUTES-NEED-AN-ID, spec://org.vibevm.core/vibevm/common/PROP-078#MODEL-READER-ERRORS, spec://org.vibevm.core/vibevm/common/PROP-078#ABSENT-ATTRIBUTES-COMPATIBLE, spec://org.vibevm.core/vibevm/common/PROP-078#PROJECTION-READ-KEEPS-WORKING. Status: all seven become impl/done in this entry (the kind/key/label halves of MODEL-ATTRIBUTES-NEED-AN-ID and MODEL-READER-ERRORS landed in POLY-MODEL-ATTRS-1).

**Decisions already made.**
- A child element named `relates` is a relation only when it has no `title` attribute; with a `title` it stays a named section with id `relates`, as before. This is the same discriminator the reader already uses for documentation blocks.
- Order of checks for a `relates` child inside `fn section`: (1) the section has no id → `no_id_message("relates")`; (2) a block or a child section was already read → placement error; (3) attributes other than `verb` and `ref` → the existing `only_attrs` refusal (`the <relates> element has no `{k}` attribute — the dialect's vocabulary is closed`); (4) missing `verb`, then missing `ref`; (5) unknown verb; (6) bad ref; (7) content.
- Messages, exactly (the reader's `Parser::err` appends the position). The first four are PROP-078 text; the two "requires" messages are decided here because the PROP names no message for a missing attribute:
  ```
  a <relates> element must come before the blocks and child sections of its section
  the `verb` attribute of <relates> has the unknown value `{value}` — the verbs are references, refines, supersedes, serves
  the `ref` attribute of <relates> must be a spec:// address with an anchor, got `{value}`
  a <relates> element has no content
  the <relates> element requires a `verb` attribute
  the <relates> element requires a `ref` attribute
  ```
- A ref passes the reader when it starts with `spec://` and the text after its first `#` is non-empty. The full address parse is the check cell's job (POLY-MODEL-CHECK-2), because vibe-specdoc does not depend on vibe-spec.
- `<relates .../>` and `<relates ...></relates>` both read; any event between the start and the end tag (text, whitespace text, an element) is "has no content".
- A `<status>` after a `<relates>` is refused by the existing rule that a section `<status>` must be the first child.
- `relates` at document level (a child of `<spec>`) keeps the existing refusal `the dialect has no <relates> element (inside <spec>) — the vocabulary is closed`.
- The reader opens no semantic region for `relates` (no `begin_semantic` / `end_semantic`): the annotated Markdown projection pairs reader regions with Markdown writer sites in `mapped_nodes`, and the Markdown writer writes nothing for a relation.
- Relations are stored in written order; duplicates are kept. The writer emits one self-closing element per relation, after the section's `<status>` and before its blocks, attributes `verb` then `ref`.
- Gates: vibe-specdoc is exempt from the conform gates (no-unwrap and doctest rules do not bind it); the 600-line budget does. After POLY-MODEL-ATTRS-1: xml_in_descent.rs about 357 lines (this entry adds about 55), xml_out.rs about 466 (adds 11), xml_support.rs about 311 (adds 8). `cargo clippy -p vibe-specdoc --all-targets -- -D warnings` must pass. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. In `xml_support.rs` add:
   ```rust
   /// Whether `value` passes the reader's check of a relation target
   /// (PROP-078 ##RELATES-ELEMENT-XML): it starts with `spec://` and the text
   /// after its first `#` is non-empty. The full address parse is the check
   /// cell's, because this crate does not depend on vibe-spec.
   pub(super) fn is_relation_ref(value: &str) -> bool {
       value.starts_with("spec://")
           && value
               .split_once('#')
               .is_some_and(|(_, anchor)| !anchor.is_empty())
   }
   ```
2. In `xml_in_descent.rs` extend the imports: add `Relation` and `RelationVerb` to the `use crate::doc::{..}` list, and add `is_relation_ref` and `no_id_message` to the `use super::xml_support::{..}` list (that list already holds `only_attrs`, and `take_model_attrs` since POLY-MODEL-ATTRS-1; do not add a name twice). `Ev` and `Error` are already imported. Then add this method to the `impl<'a> Parser<'a>` block:
   ```rust
   /// One `<relates verb=".." ref=".."/>` (PROP-078 ##RELATES-ELEMENT-XML).
   fn relates_element(
       &mut self,
       attrs: &[(String, String)],
       at: (usize, usize),
       was_empty: bool,
   ) -> Result<Relation> {
       only_attrs(attrs, &["verb", "ref"], "relates", at, self)?;
       let Some((_, verb)) = attrs.iter().find(|(k, _)| k == "verb") else {
           return Err(self.err(at, "the <relates> element requires a `verb` attribute".into()));
       };
       let Some((_, target)) = attrs.iter().find(|(k, _)| k == "ref") else {
           return Err(self.err(at, "the <relates> element requires a `ref` attribute".into()));
       };
       let Some(verb) = RelationVerb::parse(verb) else {
           return Err(self.err(
               at,
               format!("the `verb` attribute of <relates> has the unknown value `{verb}` — the verbs are references, refines, supersedes, serves"),
           ));
       };
       if !is_relation_ref(target) {
           return Err(self.err(
               at,
               format!("the `ref` attribute of <relates> must be a spec:// address with an anchor, got `{target}`"),
           ));
       }
       if !was_empty {
           match self.evs.get(self.i) {
               Some(Ev::End(n)) if n == "relates" => self.i += 1,
               Some(_) => {
                   let at2 = self.poss[self.i];
                   return Err(self.err(at2, "a <relates> element has no content".into()));
               }
               None => {
                   return Err(Error::at(0, "unexpected end of input — <relates> never closed"));
               }
           }
       }
       Ok(Relation {
           verb,
           target: target.clone(),
       })
   }
   ```
3. In `fn section` of `xml_in_descent.rs`, directly after the arm `"status" => { .. }` (the one that refuses a non-first status), insert:
   ```rust
                   "relates" if !attrs.iter().any(|(k, _)| k == "title") => {
                       if s.id.is_none() {
                           return Err(self.err(at, no_id_message("relates")));
                       }
                       if !blocks.is_empty() || have_subsection {
                           return Err(self.err(
                               at,
                               "a <relates> element must come before the blocks and child sections of its section".into(),
                           ));
                       }
                       let relation = self.relates_element(&attrs, at, was_empty)?;
                       s.relations.push(relation);
                   }
   ```
   In `xml_out.rs` `fn section`, between the `if let Some(st) = &s.status { .. }` block and `for b in &s.blocks {`, insert:
   ```rust
       for relation in &s.relations {
           empty(
               w,
               depth + 1,
               "relates",
               &[
                   ("verb", relation.verb.as_str().to_string()),
                   ("ref", relation.target.clone()),
               ],
           );
       }
   ```
4. Add `#[cfg(test)] mod xml_relates_tests;` to `lib.rs` and create `crates/vibe-specdoc/src/xml_relates_tests.rs` (header `//! Reader and writer tests of the PROP-078 relates element.`, then `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#RELATES-ELEMENT-XML");`; imports `std::path::Path`, `crate::doc::{Relation, RelationVerb}`, `crate::{CONVERTER_RECIPE, SourceKind, from_xml, project_spec_text, to_markdown, to_xml}`) with:
   ```rust
   const WITH_MODEL: &str = concat!(
       "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <title id=\"remember-me\">Remember me</title>\n",
       "  <FR-003 title=\"FR-003\" kind=\"req\" key=\"FR-003\" label=\"speckit:functional-requirement\">\n",
       "    <status stage=\"spec\" state=\"done\"/>\n",
       "    <relates verb=\"refines\" ref=\"spec://org.acme/session-policy/openspec/session#Idle_timeout\"/>\n",
       "    <relates verb=\"references\" ref=\"spec://org.acme/auth/common/SESSION#IDLE\"/>\n",
       "    <relates verb=\"refines\" ref=\"spec://org.acme/session-policy/openspec/session#Idle_timeout\"/>\n",
       "    <p>System MUST keep a remembered session for at most 30 days.</p>\n",
       "    <p><RETENTION fact=\"true\" status=\"impl/done\">Remembered sessions expire.</RETENTION></p>\n",
       "  </FR-003>\n",
       "</spec>\n",
   );

   const WITHOUT_MODEL: &str = concat!(
       "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <title id=\"remember-me\">Remember me</title>\n",
       "  <FR-003 title=\"FR-003\">\n",
       "    <status stage=\"spec\" state=\"done\"/>\n",
       "    <p>System MUST keep a remembered session for at most 30 days.</p>\n",
       "    <p><RETENTION fact=\"true\" status=\"impl/done\">Remembered sessions expire.</RETENTION></p>\n",
       "  </FR-003>\n",
       "</spec>\n",
   );

   /// A document whose only top-level section is `R` with `body` inside.
   fn in_section(body: &str) -> String {
       format!("<spec xmlns=\"https://vibevm.org/spec/1\">\n  <R title=\"R\">\n    {body}\n  </R>\n</spec>\n")
   }
   ```
   and these tests:
   - `relations_round_trip_in_written_order_with_duplicates`: `from_xml(WITH_MODEL)`; `sections[0].relations` equals `[Relation { verb: RelationVerb::Refines, target: "spec://org.acme/session-policy/openspec/session#Idle_timeout" }, Relation { verb: RelationVerb::References, target: "spec://org.acme/auth/common/SESSION#IDLE" }, Relation { verb: RelationVerb::Refines, target: "spec://org.acme/session-policy/openspec/session#Idle_timeout" }]` (targets as `String`); `sections[0].status.is_some()`; `sections[0].blocks.len() == 2`; `to_xml(&doc) == WITH_MODEL`.
   - `every_verb_has_one_wire_spelling`: the pairs `(RelationVerb::References, "references")`, `(RelationVerb::Refines, "refines")`, `(RelationVerb::Supersedes, "supersedes")`, `(RelationVerb::Serves, "serves")` round-trip through `as_str` and `RelationVerb::parse`; `RelationVerb::parse("implements") == None`.
   - `relates_after_a_block_or_child_section_is_refused`: `in_section("<p>x</p>\n    <relates verb=\"refines\" ref=\"spec://a/b/c#d\"/>")` and `in_section("<S title=\"S\"/>\n    <relates verb=\"refines\" ref=\"spec://a/b/c#d\"/>")` both err with a message that starts with `a <relates> element must come before the blocks and child sections of its section`.
   - `an_unknown_verb_is_refused`: `in_section("<relates verb=\"implements\" ref=\"spec://a/b/c#d\"/>")` errs; message starts with ``the `verb` attribute of <relates> has the unknown value `implements` — the verbs are references, refines, supersedes, serves``.
   - `a_ref_without_scheme_or_anchor_is_refused`: for each ref `org.acme/auth/common/SESSION#IDLE`, `spec://org.acme/auth/common/SESSION`, `spec://org.acme/auth/common/SESSION#`, `in_section(&format!("<relates verb=\"refines\" ref=\"{value}\"/>"))` errs with a message that starts with the ref message of the decisions, `{value}` replaced by the ref.
   - `relates_has_no_content_and_exactly_two_attributes`: `<relates verb="refines" ref="spec://a/b/c#d">text</relates>` errs with `a <relates> element has no content`; `<relates verb="refines" ref="spec://a/b/c#d"></relates>` reads one relation; `<relates ref="spec://a/b/c#d"/>` errs with ``the <relates> element requires a `verb` attribute``; `<relates verb="refines"/>` errs with ``the <relates> element requires a `ref` attribute``; `<relates verb="refines" ref="spec://a/b/c#d" note="x"/>` errs with a message containing ``the <relates> element has no `note` attribute``. Each goes through `in_section`.
   - `a_section_without_an_id_cannot_carry_relates`: `"<spec xmlns=\"https://vibevm.org/spec/1\">\n  <section title=\"T\">\n    <relates verb=\"refines\" ref=\"spec://a/b/c#d\"/>\n  </section>\n</spec>\n"` errs with a message that starts with ``a <section> without an `id` cannot carry `relates` — only a section with an id is a unit``.
   - `a_named_section_called_relates_still_reads`: `"<spec xmlns=\"https://vibevm.org/spec/1\">\n  <relates title=\"Relates\">\n    <p>x</p>\n  </relates>\n</spec>\n"` reads one section with id `Some("relates")`, title `Relates` and no relations.
   - `the_projection_leaves_the_model_out`: `project_spec_text(Path::new("D.xml"), WITH_MODEL).unwrap()` equals `project_spec_text(Path::new("D.xml"), WITHOUT_MODEL).unwrap()`, and its `.1` is `SourceKind::XmlProjected`; `to_markdown(&from_xml(WITH_MODEL).unwrap())` contains `RETENTION` and contains neither `relates` nor `speckit:functional-requirement`.
   - `a_document_without_the_model_is_unchanged`: `to_xml(&from_xml(WITHOUT_MODEL).unwrap()) == WITHOUT_MODEL`, every section has empty `relations`, and `CONVERTER_RECIPE == "specdoc/4"`.
5. In `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` change `status="spec/done"` to `status="impl/done"` in exactly these seven opening tags: `<MODEL-ATTRIBUTES-NEED-AN-ID fact="true" status="spec/done">`, `<MODEL-READER-ERRORS fact="true" status="spec/done">`, `<ABSENT-ATTRIBUTES-COMPATIBLE fact="true" status="spec/done">`, `<PROJECTION-READ-KEEPS-WORKING fact="true" status="spec/done">`, `<UNIT-RELATIONS fact="true" status="spec/done">`, `<RELATION-VERBS fact="true" status="spec/done">`, `<RELATES-ELEMENT-XML fact="true" status="spec/done">`.
6. Run the check, then `cargo test -p vibe-specdoc` (the golden tests `tests/redbook_roundtrip.rs`, `tests/docs_corpus.rs` and the annotated-projection tests must still pass unchanged), `cargo fmt -p vibe-specdoc` and `cargo clippy -p vibe-specdoc --all-targets -- -D warnings`.

**Not in this entry.** Resolving a relation target (POLY-MODEL-UNITS-7), the full `SpecAddress` parse of a ref (POLY-MODEL-CHECK-2), relations at document level or on facts, and any Markdown spelling of a relation.

Entries that write `crates/vibe-specdoc/src/lib.rs`, `crates/vibe-specdoc/src/xml_support.rs`, `crates/vibe-specdoc/src/xml_in_descent.rs`, `crates/vibe-specdoc/src/xml_out.rs` or `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` run one after another.
