# POLY-MODEL-ATTRS-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_specdoc::from_xml` reads the attributes `kind`, `key` and `label` of a section into new `Section` fields, refuses a wrong value or a section without an id with the PROP-078 messages, and `to_xml` writes them back byte for byte in the order `id`, `title`, `kind`, `key`, `label`, `when`.

**Write.** `crates/vibe-specdoc/src/doc.rs`, `crates/vibe-specdoc/src/doc/unit.rs` (new), `crates/vibe-specdoc/src/lib.rs`, `crates/vibe-specdoc/src/xml_support.rs`, `crates/vibe-specdoc/src/xml_in_descent.rs`, `crates/vibe-specdoc/src/xml_out.rs`, `crates/vibe-specdoc/src/md_in.rs`, `crates/vibe-specdoc/src/xml_model_tests.rs` (new), `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-specdoc --lib xml_model_tests::`

**Depends on.** none

**Read first.**
- `crates/vibe-specdoc/src/doc.rs`: `struct Section` (fields `id`, `title`, `status`, `when`, `blocks`, `sections`; derives `Debug, Clone, Default, PartialEq, Eq`), `NoteKind` (the `ALL` / `as_str` / `parse` / `Display` pattern to copy)
- `crates/vibe-specdoc/src/xml_in_descent.rs`: `fn section` (the two `only_attrs_slot` calls, `take_when`, the `Section { .. }` literal)
- `crates/vibe-specdoc/src/xml_support.rs`: `only_attrs`, `only_attrs_slot`, `take_when`
- `crates/vibe-specdoc/src/xml_in.rs`: `Parser::err` (appends ` (line L, column C)` to every message)
- `crates/vibe-specdoc/src/xml_out.rs`: `fn section`, `push_when`
- `crates/vibe-specdoc/src/md_in.rs`: the `Section { .. }` literal inside `flat.push((` (about line 122)
- `crates/vibe-specdoc/src/xml_out_tests.rs`: `canonical_form_is_pinned` (test style)
- `crates/vibe-specdoc/src/lib.rs`: module list, `#[cfg(test)]` test modules, `pub use doc::Vocabulary;`

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-078#SECTION-FIELDS, spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-KINDS, spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-KEY, spec://org.vibevm.core/vibevm/common/PROP-078#SECTION-ATTRIBUTES-XML, spec://org.vibevm.core/vibevm/common/PROP-078#SECTION-ATTRIBUTE-ORDER. Status: SECTION-FIELDS, UNIT-KINDS, UNIT-KEY, SECTION-ATTRIBUTES-XML and SECTION-ATTRIBUTE-ORDER become impl/done in this entry. This entry also implements the kind/key/label half of `MODEL-READER-ERRORS` and `MODEL-ATTRIBUTES-NEED-AN-ID`; those two stay `spec/done` (POLY-MODEL-RELATES-1 finishes them).

**Decisions already made.**
- `Section` gains four public fields, inserted after `when` and before `blocks`: `kind: Option<UnitKind>`, `key: Option<String>`, `label: Option<String>`, `relations: Vec<Relation>`. The `relations` field and the types `Relation` and `RelationVerb` are added here, not in POLY-MODEL-RELATES-1, so `Section` changes shape once; this entry never fills `relations` and the writer does not write it yet.
- The new types live in the new file `crates/vibe-specdoc/src/doc/unit.rs` (doc.rs is 575 lines, budget 600). `doc.rs` declares `mod unit;` and `pub use unit::{Relation, RelationVerb, UnitKind, is_unit_key, is_unit_label};`. `lib.rs` replaces `pub use doc::Vocabulary;` with `pub use doc::{Relation, RelationVerb, UnitKind, Vocabulary, is_unit_key, is_unit_label};`.
- `is_unit_key` and `is_unit_label` are public so later readers (dialect recipes, the check cell) reuse one rule. A key is valid when it is non-empty, no character satisfies `char::is_control`, and `s.trim() == s`. A label is valid when it matches `[a-z][a-z0-9-]*:[a-z][a-z0-9-]*`.
- Only two `Section { .. }` literals exist in the workspace (grep `Section {` at 3bf4a7285; every other hit is `NodeKind::Section`, `XSection` or an unrelated type): `md_in.rs` (gets `..Default::default()` as its last line, so md_in.rs grows from 591 to 592 lines) and `xml_in_descent.rs` (gets the four fields explicitly). No other crate needs an edit.
- Reader order inside `fn section`: the widened allow-list check first, then `take_when`, then the new `take_model_attrs`, then the existing `title` check. Inside `take_model_attrs`: the no-id check first (attributes tested in the order `kind`, `key`, `label`; the first present one is named), then the `kind` value, then `key`, then `label`.
- Messages, exactly (the reader's `Parser::err` appends the position):
  ```
  the `kind` attribute of <{element}> has the unknown value `{value}` — the kinds are req, scenario, principle, prop, design, guide
  the `key` attribute of <{element}> must be non-empty text without control characters and without surrounding whitespace
  the `label` attribute of <{element}> must look like `dialect:word` in lowercase, got `{value}`
  a <section> without an `id` cannot carry `{name}` — only a section with an id is a unit
  ```
  `{element}` is `section` for the generic form and the element name (the id) for the named form. The dash is U+2014.
- The no-id message is built by a `pub(super) fn no_id_message(name: &str) -> String` in xml_support.rs, because POLY-MODEL-RELATES-1 reuses it with `name = "relates"`.
- `CONVERTER_RECIPE` stays `specdoc/4`. A document without the three attributes reads and writes exactly as today.
- Gates: vibe-specdoc is exempt from the conform gates (`[[rust.exempt]] unit = "vibe-specdoc"` in conform.toml), so the no-unwrap and doctest rules do not bind it; the 600-line budget does. Current sizes: doc.rs 575, xml_support.rs 241, xml_in_descent.rs 349, xml_out.rs 457, md_in.rs 591, lib.rs 189; none may pass 600. New files start with `specmark::scope!`; new public functions carry `#[spec(implements = ..)]` exactly as written below. `cargo clippy -p vibe-specdoc --all-targets -- -D warnings` must pass. `specmap.json` is regenerated by the lead, never by the executor.

**Tests and steps.**
1. Create `crates/vibe-specdoc/src/doc/unit.rs` with exactly this content:
   ```rust
   //! The unit model of PROP-078: what a section that has an id may state
   //! about itself. A kind says what the unit is, a key keeps the name its
   //! own dialect gave it, a label carries a dialect description the kernel
   //! never interprets, and relations point at other units by address.

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#SECTION-FIELDS");

   use specmark::spec;
   use std::fmt;

   /// What a unit is (PROP-078 ##UNIT-KINDS). The first three kinds carry
   /// kernel rules; the last three are the descriptive kinds the specmap
   /// engine already knows.
   ///
   /// ```
   /// use vibe_specdoc::UnitKind;
   ///
   /// assert_eq!(UnitKind::parse("req"), Some(UnitKind::Req));
   /// assert_eq!(UnitKind::Scenario.as_str(), "scenario");
   /// assert_eq!(UnitKind::parse("requirement"), None);
   /// ```
   #[derive(Debug, Clone, Copy, PartialEq, Eq)]
   pub enum UnitKind {
       Req,
       Scenario,
       Principle,
       Prop,
       Design,
       Guide,
   }

   impl UnitKind {
       /// Every kind, in the order the reader's refusal lists them.
       pub const ALL: &'static [UnitKind] = &[
           UnitKind::Req,
           UnitKind::Scenario,
           UnitKind::Principle,
           UnitKind::Prop,
           UnitKind::Design,
           UnitKind::Guide,
       ];

       /// The wire spelling.
       #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-KINDS")]
       pub fn as_str(self) -> &'static str {
           match self {
               UnitKind::Req => "req",
               UnitKind::Scenario => "scenario",
               UnitKind::Principle => "principle",
               UnitKind::Prop => "prop",
               UnitKind::Design => "design",
               UnitKind::Guide => "guide",
           }
       }

       /// The kind with this wire spelling, or `None`.
       #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-KINDS")]
       pub fn parse(s: &str) -> Option<UnitKind> {
           UnitKind::ALL.iter().copied().find(|k| k.as_str() == s)
       }
   }

   impl fmt::Display for UnitKind {
       fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
           f.write_str(self.as_str())
       }
   }

   /// The verb of a relation (PROP-078 ##RELATION-VERBS).
   ///
   /// ```
   /// use vibe_specdoc::RelationVerb;
   ///
   /// assert_eq!(RelationVerb::parse("refines"), Some(RelationVerb::Refines));
   /// assert_eq!(RelationVerb::Serves.as_str(), "serves");
   /// assert_eq!(RelationVerb::parse("implements"), None);
   /// ```
   #[derive(Debug, Clone, Copy, PartialEq, Eq)]
   pub enum RelationVerb {
       References,
       Refines,
       Supersedes,
       Serves,
   }

   impl RelationVerb {
       /// Every verb, in the order the reader's refusal lists them.
       pub const ALL: &'static [RelationVerb] = &[
           RelationVerb::References,
           RelationVerb::Refines,
           RelationVerb::Supersedes,
           RelationVerb::Serves,
       ];

       /// The wire spelling.
       #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#RELATION-VERBS")]
       pub fn as_str(self) -> &'static str {
           match self {
               RelationVerb::References => "references",
               RelationVerb::Refines => "refines",
               RelationVerb::Supersedes => "supersedes",
               RelationVerb::Serves => "serves",
           }
       }

       /// The verb with this wire spelling, or `None`.
       #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#RELATION-VERBS")]
       pub fn parse(s: &str) -> Option<RelationVerb> {
           RelationVerb::ALL.iter().copied().find(|v| v.as_str() == s)
       }
   }

   impl fmt::Display for RelationVerb {
       fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
           f.write_str(self.as_str())
       }
   }

   /// One relation a unit states: a verb and the full `spec://` address of
   /// the target, exactly as written (PROP-078 ##UNIT-RELATIONS).
   #[derive(Debug, Clone, PartialEq, Eq)]
   pub struct Relation {
       pub verb: RelationVerb,
       pub target: String,
   }

   /// Whether `s` may be a unit key (PROP-078 ##UNIT-KEY): non-empty, no
   /// control character, no leading or trailing whitespace.
   ///
   /// ```
   /// use vibe_specdoc::is_unit_key;
   ///
   /// assert!(is_unit_key("Idle timeout"));
   /// assert!(!is_unit_key(" Idle timeout"));
   /// assert!(!is_unit_key(""));
   /// ```
   #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-KEY")]
   pub fn is_unit_key(s: &str) -> bool {
       !s.is_empty() && !s.chars().any(char::is_control) && s.trim() == s
   }

   /// Whether `s` may be a unit label (PROP-078 ##UNIT-LABEL):
   /// `[a-z][a-z0-9-]*:[a-z][a-z0-9-]*`.
   ///
   /// ```
   /// use vibe_specdoc::is_unit_label;
   ///
   /// assert!(is_unit_label("speckit:user-story"));
   /// assert!(!is_unit_label("SpecKit:story"));
   /// assert!(!is_unit_label("speckit"));
   /// ```
   #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-LABEL")]
   pub fn is_unit_label(s: &str) -> bool {
       let word = |part: &str| {
           let mut chars = part.chars();
           chars.next().is_some_and(|c| c.is_ascii_lowercase())
               && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
       };
       s.split_once(':')
           .is_some_and(|(dialect, name)| word(dialect) && word(name))
   }
   ```
2. In `doc.rs` add, directly after the line `use progress_core::model::{Action, ArtifactRequirements, Audience, Stage, State, nearest};`, the two lines `mod unit;` and `pub use unit::{Relation, RelationVerb, UnitKind, is_unit_key, is_unit_label};`. In `struct Section`, after the field `pub when: Option<Cond>,` insert:
   ```rust
       /// The unit's kind (PROP-078 ##UNIT-KINDS); `None` for a plain unit.
       pub kind: Option<UnitKind>,
       /// The name the unit's dialect gives it, verbatim (##UNIT-KEY).
       pub key: Option<String>,
       /// A dialect-qualified description the kernel never reads (##UNIT-LABEL).
       pub label: Option<String>,
       /// The relations the unit states, in written order (##UNIT-RELATIONS).
       pub relations: Vec<Relation>,
   ```
   In `lib.rs` replace `pub use doc::Vocabulary;` with `pub use doc::{Relation, RelationVerb, UnitKind, Vocabulary, is_unit_key, is_unit_label};` and add `#[cfg(test)] mod xml_model_tests;` beside the other `#[cfg(test)]` modules. In `md_in.rs`, in the `Section { .. }` literal inside `flat.push((`, add `..Default::default()` after `sections: Vec::new(),`.
3. In `xml_support.rs` change the import to `use crate::doc::{Block, Cond, StatusEl, UnitKind, Vocabulary, is_unit_key, is_unit_label};` and add these two functions after `take_when`:
   ```rust
   /// The refusal of PROP-078 ##MODEL-ATTRIBUTES-NEED-AN-ID for `name`
   /// (`kind`, `key`, `label` or `relates`).
   pub(super) fn no_id_message(name: &str) -> String {
       format!("a <section> without an `id` cannot carry `{name}` — only a section with an id is a unit")
   }

   /// The unit model's three section attributes (PROP-078
   /// ##SECTION-ATTRIBUTES-XML): `kind` in its wire spelling, `key` and
   /// `label` checked against ##UNIT-KEY and ##UNIT-LABEL. Only a section
   /// with an id is a unit (##MODEL-ATTRIBUTES-NEED-AN-ID).
   pub(super) fn take_model_attrs(
       attrs: &[(String, String)],
       element: &str,
       has_id: bool,
       at: (usize, usize),
       p: &Parser<'_>,
   ) -> Result<(Option<UnitKind>, Option<String>, Option<String>)> {
       let get = |name: &str| {
           attrs
               .iter()
               .find(|(k, _)| k == name)
               .map(|(_, v)| v.clone())
       };
       if !has_id {
           for name in ["kind", "key", "label"] {
               if get(name).is_some() {
                   return Err(p.err(at, no_id_message(name)));
               }
           }
       }
       let kind = match get("kind") {
           None => None,
           Some(value) => match UnitKind::parse(&value) {
               Some(kind) => Some(kind),
               None => {
                   return Err(p.err(
                       at,
                       format!("the `kind` attribute of <{element}> has the unknown value `{value}` — the kinds are req, scenario, principle, prop, design, guide"),
                   ));
               }
           },
       };
       let key = get("key");
       if key.as_deref().is_some_and(|value| !is_unit_key(value)) {
           return Err(p.err(
               at,
               format!("the `key` attribute of <{element}> must be non-empty text without control characters and without surrounding whitespace"),
           ));
       }
       let label = get("label");
       if let Some(value) = label.as_deref().filter(|value| !is_unit_label(value)) {
           return Err(p.err(
               at,
               format!("the `label` attribute of <{element}> must look like `dialect:word` in lowercase, got `{value}`"),
           ));
       }
       Ok((kind, key, label))
   }
   ```
4. In `xml_in_descent.rs`: add `take_model_attrs` to the `use super::xml_support::{..}` list; in `fn section` replace `&["id", "title"]` with `&["id", "title", "kind", "key", "label"]` and `&["title"]` with `&["title", "kind", "key", "label"]` in the two `only_attrs_slot` calls; directly after `let when = take_when(attrs, at, self)?;` add `let (kind, key, label) = take_model_attrs(attrs, element_name, id.is_some(), at, self)?;`; in the `let mut s = Section { .. }` literal add the lines `kind,`, `key,`, `label,` and `relations: Vec::new(),` after `when,`. In `xml_out.rs` `fn section`, directly after `attrs.push(("title", s.title.clone()));` insert:
   ```rust
       if let Some(kind) = s.kind {
           attrs.push(("kind", kind.as_str().to_string()));
       }
       if let Some(key) = &s.key {
           attrs.push(("key", key.clone()));
       }
       if let Some(label) = &s.label {
           attrs.push(("label", label.clone()));
       }
   ```
5. Create `crates/vibe-specdoc/src/xml_model_tests.rs` (header doc comment `//! Reader and writer tests of the PROP-078 section attributes.`, then `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#SECTION-ATTRIBUTES-XML");` (DESIGN section 14: every new file), then `use crate::doc::{Cond, CondOs, Section, SpecDoc, UnitKind, Vocabulary};` and `use crate::{from_xml, from_xml_with, to_xml};`) with these constants and ten tests:
   ```rust
   const ROUND_TRIP: &str = concat!(
       "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <title id=\"session\">Session</title>\n",
       "  <Idle_timeout title=\"Idle timeout\" kind=\"req\" key=\"Idle timeout\">\n",
       "    <p>The system SHALL end a session after 15 minutes without activity.</p>\n",
       "    <Idle_timeout-s-Active_session_is_kept title=\"Active session is kept\" kind=\"scenario\" key=\"Active session is kept\">\n",
       "      <p>WHEN a request arrives within 15 minutes THEN the session stays open.</p>\n",
       "    </Idle_timeout-s-Active_session_is_kept>\n",
       "  </Idle_timeout>\n",
       "  <section id=\"2-retention\" title=\"Retention\" kind=\"principle\" label=\"speckit:principle\">\n",
       "    <p>Sessions are never kept longer than needed.</p>\n",
       "  </section>\n",
       "</spec>\n",
   );

   const DOC_VOCABULARY: &str = concat!(
       "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <Install title=\"Install\" kind=\"guide\" when=\"os:linux\">\n",
       "    <p>Run the installer.</p>\n",
       "  </Install>\n",
       "</spec>\n",
   );

   const PLAIN: &str = concat!(
       "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <three-bands title=\"Three\">\n",
       "    <p>body</p>\n",
       "  </three-bands>\n",
       "</spec>\n",
   );

   /// A one-section document whose section element is `element`.
   fn one(element: &str) -> String {
       format!("<spec xmlns=\"https://vibevm.org/spec/1\">\n  {element}\n</spec>\n")
   }
   ```
   - `kind_key_and_label_round_trip_byte_for_byte`: `from_xml(ROUND_TRIP)`; `sections[0]` has kind `Some(UnitKind::Req)`, key `Some("Idle timeout")`, label `None`; `sections[0].sections[0]` has kind `Some(UnitKind::Scenario)` and key `Some("Active session is kept")`; `sections[1]` has id `Some("2-retention")`, kind `Some(UnitKind::Principle)`, key `None`, label `Some("speckit:principle")`; `to_xml(&doc) == ROUND_TRIP`.
   - `the_writer_orders_title_kind_key_label_then_when`: a `SpecDoc { sections: vec![a, b], ..Default::default() }` where `a = Section { id: Some("R".into()), title: "R".into(), kind: Some(UnitKind::Req), key: Some("K".into()), label: Some("a:b".into()), when: Some(Cond::Os(CondOs::Linux)), ..Default::default() }` and `b = Section { id: Some("1-r".into()), title: "T".into(), kind: Some(UnitKind::Design), ..Default::default() }`; `to_xml` contains `<R title="R" kind="req" key="K" label="a:b" when="os:linux">` and `<section id="1-r" title="T" kind="design">`.
   - `every_kind_has_one_wire_spelling`: for the six pairs `(UnitKind::Req, "req")`, `(UnitKind::Scenario, "scenario")`, `(UnitKind::Principle, "principle")`, `(UnitKind::Prop, "prop")`, `(UnitKind::Design, "design")`, `(UnitKind::Guide, "guide")`: `as_str` gives the spelling and `UnitKind::parse` gives the kind back; `UnitKind::ALL.len() == 6`; `UnitKind::parse("Req") == None`.
   - `an_unknown_kind_is_refused`: `from_xml(&one("<R title=\"R\" kind=\"requirement\"/>"))` errs with `line == 2` and a message that starts with ``the `kind` attribute of <R> has the unknown value `requirement` — the kinds are req, scenario, principle, prop, design, guide``.
   - `a_bad_key_is_refused`: each of the attribute values `""`, `" lead"`, `"trail "`, `"tab&#x9;inside"` in `one(&format!("<R title=\"R\" key=\"{value}\"/>"))` errs with a message that starts with ``the `key` attribute of <R> must be non-empty text without control characters and without surrounding whitespace``.
   - `a_bad_label_is_refused`: each value of `SpecKit:story`, `speckit`, `speckit:`, `:story`, `speckit:user story`, `a:b:c` in `one(&format!("<R title=\"R\" label=\"{value}\"/>"))` errs with a message that starts with `format!("the `label` attribute of <R> must look like `dialect:word` in lowercase, got `{value}`")`; the values `speckit:user-story` and `openspec:purpose` read without error.
   - `a_section_without_an_id_cannot_carry_model_attributes`: for the three pairs `("kind=\"req\"", "kind")`, `("key=\"K\"", "key")`, `("label=\"a:b\"", "label")` as `(attribute, name)`, `from_xml(&one(&format!("<section title=\"T\" {attribute}/>")))` errs with a message that starts with `format!("a <section> without an `id` cannot carry `{name}` — only a section with an id is a unit")`.
   - `the_documentation_vocabulary_reads_them_too`: `from_xml_with(DOC_VOCABULARY, Vocabulary::Doc)` gives kind `Some(UnitKind::Guide)` and `when == Some(Cond::Os(CondOs::Linux))`; `to_xml` of it equals `DOC_VOCABULARY`.
   - `other_elements_still_refuse_the_attributes`: `one("<p kind=\"req\">x</p>")` errs with a message containing ``the <p> element has no `kind` attribute``; `one("<title id=\"t\" key=\"K\">T</title>")` errs with a message containing ``the <title> element has no `key` attribute``.
   - `a_document_without_model_attributes_reads_none`: `from_xml(PLAIN)` gives `sections[0].kind == None`, `key == None`, `label == None`, `relations.is_empty()`; `to_xml` of it equals `PLAIN`.
6. In `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` change `status="spec/done"` to `status="impl/done"` in exactly these five opening tags: `<UNIT-KINDS fact="true" status="spec/done">`, `<UNIT-KEY fact="true" status="spec/done">`, `<SECTION-FIELDS fact="true" status="spec/done">`, `<SECTION-ATTRIBUTES-XML fact="true" status="spec/done">`, `<SECTION-ATTRIBUTE-ORDER fact="true" status="spec/done">`. Run the check, then `cargo test -p vibe-specdoc` (the existing golden tests, for example `xml_out_tests::canonical_form_is_pinned` and `tests/redbook_roundtrip.rs`, prove that documents without the attributes are unchanged), `cargo fmt -p vibe-specdoc` and `cargo clippy -p vibe-specdoc --all-targets -- -D warnings`.

**Not in this entry.** The `<relates>` element (POLY-MODEL-RELATES-1), `has_model_attributes` and the Markdown refusal (POLY-MODEL-ATTRS-2), any Markdown spelling of the attributes, and any change to `to_markdown` or `md_out.rs`.

Entries that write `crates/vibe-specdoc/src/lib.rs`, `crates/vibe-specdoc/src/xml_support.rs`, `crates/vibe-specdoc/src/xml_in_descent.rs`, `crates/vibe-specdoc/src/xml_out.rs` or `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` run one after another.
