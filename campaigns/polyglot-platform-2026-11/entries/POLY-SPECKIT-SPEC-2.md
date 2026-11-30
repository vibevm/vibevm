# POLY-SPECKIT-SPEC-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** Lowering a Spec Kit tree gives, for every admitted `specs/<feature>/spec.md`, the document `<feature>/spec` in space `change` with its title (prefix `Feature Specification: ` removed, the feature name when there is no title line), its preamble (front matter as a `yaml` fence, header lines as text), one section without an id per `##`/`###` heading with its body lowered by `lower_blocks`, separator lines consumed, and an unclosed fence or comment reported.

**Write.** `crates/vibe-dialect/src/speckit/mod.rs`, `crates/vibe-dialect/src/speckit/body.rs` (new), `crates/vibe-dialect/src/speckit/spec.rs` (new), `crates/vibe-dialect/tests/speckit_spec_outline.rs` (new), `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --test speckit_spec_outline`

**Depends on.** POLY-SPECKIT-SPEC-1, POLY-DIALECT-BLOCKS, POLY-MODEL-ATTRS

**Read first.**
- `crates/vibe-dialect/src/speckit/mod.rs` (POLY-SPECKIT-SPEC-1): `Admitted`, `lower`, `admit`, `settle_collisions`, `feature_change`.
- `crates/vibe-dialect/src/speckit/lex.rs` (POLY-SPECKIT-LEX-1): `Lexed`, `Line`, `Heading`, `Outline`, `lex`, `Lexed::body`.
- `crates/vibe-dialect/src/blocks.rs` (exists once POLY-DIALECT-BLOCKS is done): `pub fn lower_blocks(markdown: &str, file: &str, first_line: u32) -> (Vec<BlockNode>, Vec<Diagnostic>)`; a heading in a body becomes a `text` fence with the Info diagnostic `a heading inside the body of a unit is kept verbatim as text`.
- `crates/vibe-specdoc/src/doc.rs` and `doc/unit.rs` (POLY-MODEL-ATTRS): `SpecDoc` (`title`, `status`, `preamble`, `sections`, derives `Default`), `Title { text, id }`, `Section` (with `kind`, `key`, `label`, `relations`, derives `Default`), `Block::Fence { lang, fact, text }`, `BlockNode::plain`, `UnitKind`.
- `crates/vibe-specdoc/src/xml_out.rs`: `to_xml` (two-space indent, the id as element name when it can be one, `<section title="..">` for a section without id, text never re-indented).
- `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml` section `<lines>` and SPEC-DOCUMENT-PATH, SPEC-TITLE, SPEC-HEADER-LINES.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-083#SPEC-DOCUMENT-PATH`, `#SPEC-TITLE`, `#SPEC-HEADER-LINES`, `#SEPARATOR-LINE`, `#RULE-UNCLOSED-REGION`, and in part `#BODY-TEXT`, `#OUTLINE-HEADINGS`, `#FRONT-MATTER`, `#UNIT-LINE-RANGES`. Status: SPEC-DOCUMENT-PATH, SPEC-TITLE, SPEC-HEADER-LINES, SEPARATOR-LINE and RULE-UNCLOSED-REGION become impl/done in this entry (step 5).

**Decisions already made.**
- The check before and after the work: today `vibe-dialect` has no test target `speckit_spec_outline`, so cargo fails and the wrapper exits non-zero. After the work three tests run and pass.
- Size: the plain units `Edge_Cases`, `Key_Entities` and `Assumptions` were split off into POLY-SPECKIT-SPEC-5, which replaces `spec.rs` whole. In this entry no heading opens a unit: `heads` is all `None`, so every section has no id and `units` stays empty; POLY-SPECKIT-SPEC-5 (plain units), POLY-SPECKIT-SPEC-3 (stories and scenarios) and POLY-SPECKIT-SPEC-4 (requirement and criterion items) fill the heads and the plans.
- The rules, restated. The title comes from the title line: its text after `# `, without a leading `Feature Specification: `, then trimmed with `str::trim` (decided here: the XML reader trims a document title, and PROP-081 #LOWERED-DOCUMENT-ROUND-TRIP requires that the lowered document reads back equal); without a title line the title is the feature name. Lines between the title line and the first heading line (`**Status**: Draft` included) are ordinary preamble text. Every heading line of level 2 or 3 opens a section; a section ends before the next heading line of the same or a lower level; a section without a unit has no id and its title is the heading text. The body of the preamble or a section is handed to `lower_blocks` as one text with exactly one text line per source line and `first_line` set to its first line; the title line, every separator line and every front matter line reach it as empty lines, so the diagnostics of block lowering name source lines. A front matter becomes the first block of the preamble: `Block::Fence { lang: Some("yaml"), fact: None, text: <the lines between the two ---, joined by LF> }`. Blocks of a section come before its child sections. A unit's lines run from its heading line to the last line of its section that is neither blank nor a separator line. The diagnostics of the lexer (an unclosed fence or comment) are diagnostics of the lowering.
- The body machinery lives in the new module `speckit/body.rs`, a child of `speckit/mod.rs` added for the 600-line budget, because `spec.md`, the plain documents and the constitution all build their sections with it. Its signature `assemble(file, lexed, heads, plans) -> Assembled` stays fixed; later entries add fields to `BodyPlan` (built only with `BodyPlan::default()`), so other callers never change.
- `mod.rs` from now on admits a file with its role: `spec.md` directly in the feature directory is `Role::Spec`, `tasks.md` there is `Role::Tasks`, every other Markdown file of a feature is `Role::Plain`, the constitution is `Role::Constitution`. This entry lowers `Role::Spec` only; the arms `Role::Tasks | Role::Plain => {}` and `Role::Constitution => {}` are filled by POLY-SPECKIT-OTHER-1 and POLY-SPECKIT-CONSTITUTION-1, which edit exactly those arms. Documents are sorted by `path`.
- Gates the focused check does not run: gated crate, no `unwrap`/`expect` in production code; every new file starts with `specmark::scope!`; `assemble` and `lower_spec` carry `#[spec]` edges; no item of `lib.rs` changes. File budget 600: `body.rs` ends near 170 lines, `spec.rs` near 75, `mod.rs` near 240. Run `cargo test -p vibe-dialect`, `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Create `crates/vibe-dialect/src/speckit/body.rs` with exactly this text:
   ```rust
   //! The sections of a lowered document (PROP-083 #BODY-TEXT,
   //! #BLOCKS-BEFORE-CHILDREN, #UNIT-LINE-RANGES): the outline of a file becomes
   //! the sections of a `SpecDoc`, every body reaches block lowering line for
   //! line, and every unit records the source lines it was read from.

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#BODY-TEXT");

   use std::collections::BTreeMap;
   use std::ops::Range;

   use specmark::spec;
   use vibe_specdoc::UnitKind;
   use vibe_specdoc::doc::{Block, BlockNode, Section};

   use super::lex::Lexed;
   use crate::blocks::lower_blocks;
   use crate::diagnostic::Diagnostic;
   use crate::recipe::UnitOrigin;

   /// What the edition makes of a heading that opens a unit.
   #[derive(Debug, Clone, PartialEq, Eq)]
   pub struct UnitHead {
       pub id: String,
       pub key: String,
       pub kind: Option<UnitKind>,
       pub label: Option<String>,
       /// The title of the section.
       pub title: String,
       /// The dialect values of the unit's row in `LOWERED.toml`
       /// (PROP-081 #LOWERED-MANIFEST-UNIT-ATTRS).
       pub attrs: BTreeMap<String, String>,
   }

   /// What a body holds besides its text.
   #[derive(Debug, Clone, Default, PartialEq, Eq)]
   pub struct BodyPlan {
       /// Lines of the body that are structure and reach block lowering as
       /// empty lines (#STRUCTURE-IS-CONSUMED).
       pub consumed: Vec<usize>,
   }

   /// The parts of a document that its outline gives.
   #[derive(Debug, Default)]
   pub struct Assembled {
       pub preamble: Vec<BlockNode>,
       pub sections: Vec<Section>,
       /// One origin per unit, in document order (PROP-081 #UNIT-ORIGIN).
       pub units: Vec<UnitOrigin>,
       /// What block lowering reported.
       pub diagnostics: Vec<Diagnostic>,
   }

   /// Build the preamble and the sections of a document from its outline.
   /// `heads[h]` is the unit that heading `h` opens, if any; `plans[0]` is the
   /// plan of the preamble and `plans[h + 1]` the plan of the body of heading `h`.
   #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#BODY-TEXT")]
   pub fn assemble(
       file: &str,
       lexed: &Lexed,
       heads: &[Option<UnitHead>],
       plans: &[BodyPlan],
   ) -> Assembled {
       let mut out = Assembled::default();
       if let Some(front) = &lexed.front_matter {
           out.preamble.push(BlockNode::plain(Block::Fence {
               lang: Some("yaml".to_string()),
               fact: None,
               text: front.yaml.clone(),
           }));
       }
       let (blocks, found) = body_blocks(file, lexed, lexed.body(None), plans.first());
       out.preamble.extend(blocks);
       out.diagnostics.extend(found);
       for (index, heading) in lexed.headings.iter().enumerate() {
           if heading.parent.is_none() {
               let section = build(file, lexed, heads, plans, index, &mut out);
               out.sections.push(section);
           }
       }
       out
   }

   /// The section of heading `index`, its blocks first and its child sections
   /// after them (#BLOCKS-BEFORE-CHILDREN); pushes the origins of its units in
   /// document order.
   fn build(
       file: &str,
       lexed: &Lexed,
       heads: &[Option<UnitHead>],
       plans: &[BodyPlan],
       index: usize,
       out: &mut Assembled,
   ) -> Section {
       let Some(heading) = lexed.headings.get(index) else {
           return Section::default();
       };
       let mut section = match heads.get(index).and_then(Option::as_ref) {
           Some(head) => {
               out.units.push(UnitOrigin {
                   id: head.id.clone(),
                   start_line: line_number(lexed, heading.line),
                   end_line: last_text_line(lexed, heading.line..heading.end),
                   attrs: head.attrs.clone(),
               });
               Section {
                   id: Some(head.id.clone()),
                   title: head.title.clone(),
                   kind: head.kind,
                   key: Some(head.key.clone()),
                   label: head.label.clone(),
                   ..Section::default()
               }
           }
           None => Section {
               title: heading.text.clone(),
               ..Section::default()
           },
       };
       let (blocks, found) = body_blocks(file, lexed, lexed.body(Some(index)), plans.get(index + 1));
       section.blocks = blocks;
       out.diagnostics.extend(found);
       for (child, candidate) in lexed.headings.iter().enumerate() {
           if candidate.parent == Some(index) {
               let child_section = build(file, lexed, heads, plans, child, out);
               section.sections.push(child_section);
           }
       }
       section
   }

   /// Lower the body `range` line for line (#BODY-TEXT): the title line, the
   /// separator lines, the lines of a front matter and the lines the plan
   /// consumes reach block lowering as empty lines, so line k of the text is
   /// source line s + k - 1.
   fn body_blocks(
       file: &str,
       lexed: &Lexed,
       range: Range<usize>,
       plan: Option<&BodyPlan>,
   ) -> (Vec<BlockNode>, Vec<Diagnostic>) {
       if range.is_empty() {
           return (Vec::new(), Vec::new());
       }
       let Some(first) = lexed.lines.get(range.start) else {
           return (Vec::new(), Vec::new());
       };
       let text: Vec<&str> = range
           .filter_map(|index| {
               let line = lexed.lines.get(index)?;
               Some(if consumed(lexed, plan, index) { "" } else { line.text.as_str() })
           })
           .collect();
       lower_blocks(&text.join("\n"), file, first.number)
   }

   /// Whether line `index` reaches block lowering as an empty line.
   fn consumed(lexed: &Lexed, plan: Option<&BodyPlan>, index: usize) -> bool {
       lexed.lines.get(index).is_some_and(|line| line.separator)
           || lexed.title == Some(index)
           || lexed.front_matter.as_ref().is_some_and(|front| index <= front.end)
           || plan.is_some_and(|plan| plan.consumed.contains(&index))
   }

   /// The number of line `index`.
   fn line_number(lexed: &Lexed, index: usize) -> u32 {
       lexed.lines.get(index).map_or(0, |line| line.number)
   }

   /// The number of the last line of `range` that is neither blank nor a
   /// separator line (#UNIT-LINE-RANGES).
   fn last_text_line(lexed: &Lexed, range: Range<usize>) -> u32 {
       range
           .rev()
           .filter_map(|index| lexed.lines.get(index))
           .find(|line| !line.is_blank() && !line.separator)
           .map_or(0, |line| line.number)
   }
   ```
2. Create `crates/vibe-dialect/src/speckit/spec.rs` with exactly this text:
   ```rust
   //! The feature specification `spec.md` (PROP-083 section 4): the document
   //! `<feature>/spec` in space `change`, with its title, its preamble, the
   //! sections of its `##` and `###` headings and its units.

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#SPEC-DOCUMENT-PATH");

   use specmark::spec;
   use vibe_specdoc::doc::{SpecDoc, Title};

   use super::body::{Assembled, BodyPlan, UnitHead, assemble};
   use super::lex::{Lexed, Outline, lex};
   use crate::diagnostic::Diagnostic;
   use crate::recipe::{LoweredDocument, Space};

   /// What lowering one `spec.md` gives.
   #[derive(Debug)]
   pub struct SpecLowering {
       pub document: LoweredDocument,
       pub diagnostics: Vec<Diagnostic>,
   }

   /// Lower `specs/<feature>/spec.md` (#SPEC-DOCUMENT-PATH): `source` is its
   /// path in the source tree and `path` its document path `<feature>/spec`.
   #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#SPEC-DOCUMENT-PATH")]
   pub fn lower_spec(feature: &str, source: &str, path: &str, text: &str) -> SpecLowering {
       let lexed = lex(source, text, Outline::Spec);
       let mut diagnostics = lexed.diagnostics.clone();
       let heads: Vec<Option<UnitHead>> = vec![None; lexed.headings.len()];
       let plans = vec![BodyPlan::default(); lexed.headings.len() + 1];
       let Assembled {
           preamble,
           sections,
           units,
           diagnostics: found,
       } = assemble(source, &lexed, &heads, &plans);
       diagnostics.extend(found);
       let doc = SpecDoc {
           title: Some(Title {
               text: title(&lexed, feature),
               id: None,
           }),
           preamble,
           sections,
           ..SpecDoc::default()
       };
       SpecLowering {
           document: LoweredDocument {
               path: path.to_string(),
               space: Space::Change,
               change: Some(feature.to_string()),
               source: source.to_string(),
               doc,
               units,
           },
           diagnostics,
       }
   }

   /// #SPEC-TITLE: the title text without `Feature Specification: `, trimmed,
   /// or the feature name when the file has no title line.
   fn title(lexed: &Lexed, feature: &str) -> String {
       let text = lexed
           .title
           .and_then(|index| lexed.lines.get(index))
           .and_then(|line| line.text.strip_prefix("# "));
       match text {
           Some(text) => text
               .strip_prefix("Feature Specification: ")
               .unwrap_or(text)
               .trim()
               .to_string(),
           None => feature.to_string(),
       }
   }
   ```
3. In `crates/vibe-dialect/src/speckit/mod.rs`: add `pub mod body;` and `pub mod spec;` directly after `pub mod rules;`; add `LoweredDocument` to the `use crate::recipe::{…}` list; replace the items `Admitted`, `lower`, `admit` and `settle_collisions` with exactly this text (`place`, `is_feature_name`, `is_document_path`, `routed_name` and `feature_change` stay as they are):
   ```rust
   /// What the edition makes of an admitted file (#FEATURE-FILES).
   #[derive(Debug, Clone, Copy, PartialEq, Eq)]
   enum Role {
       /// `specs/<feature>/spec.md`.
       Spec,
       /// `specs/<feature>/tasks.md`.
       Tasks,
       /// Every other Markdown file below a feature directory.
       Plain,
       /// `.specify/memory/constitution.md`.
       Constitution,
   }

   /// A file that passed every file rule.
   struct Admitted<'a> {
       source: &'a str,
       /// The document path.
       path: String,
       /// The feature; `None` for the constitution.
       feature: Option<&'a str>,
       role: Role,
       text: &'a str,
   }

   /// Lower one source tree (PROP-083 sections 2 to 10).
   #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#FEATURE-DISCOVERY")]
   fn lower(input: &SourceTree) -> Lowered {
       let mut files: Vec<&SourceFile> = input
           .files
           .iter()
           .filter(|file| in_area(AREA, &file.path))
           .collect();
       files.sort_by(|a, b| a.path.cmp(&b.path).then_with(|| a.bytes.cmp(&b.bytes)));
       files.dedup_by(|later, earlier| later.path == earlier.path);
       let mut changes: BTreeMap<String, LoweredChange> = BTreeMap::new();
       let mut admitted: Vec<Admitted<'_>> = Vec::new();
       let mut diagnostics: Vec<Diagnostic> = Vec::new();
       for file in files {
           let feature = match place(&file.path) {
               Place::Stray => {
                   diagnostics.push(rules::stray_file(&file.path));
                   continue;
               }
               Place::Feature(name) if !is_feature_name(name) => {
                   diagnostics.push(rules::feature_name_refused(&file.path, name));
                   continue;
               }
               Place::Feature(name) => {
                   changes
                       .entry(name.to_string())
                       .or_insert_with(|| feature_change(name));
                   Some(name)
               }
               Place::Constitution => None,
           };
           if let Some(found) = admit(file, feature, &mut diagnostics) {
               admitted.push(found);
           }
       }
       let admitted = settle_collisions(admitted, &mut diagnostics);
       let mut documents: Vec<LoweredDocument> = Vec::new();
       for file in &admitted {
           let feature = file.feature.unwrap_or_default();
           match file.role {
               Role::Spec => {
                   let lowered = spec::lower_spec(feature, file.source, &file.path, file.text);
                   documents.push(lowered.document);
                   diagnostics.extend(lowered.diagnostics);
               }
               Role::Tasks | Role::Plain => {}
               Role::Constitution => {}
           }
       }
       documents.sort_by(|a, b| a.path.cmp(&b.path));
       sort_diagnostics(&mut diagnostics);
       Lowered {
           documents,
           changes: changes.into_values().collect(),
           diagnostics,
       }
   }

   /// The file rules for one file of the area: Markdown only
   /// (#RULE-NON-MARKDOWN-FILE), UTF-8 only (#RULE-NOT-UTF8), a document path
   /// PROP-079 admits (#FEATURE-DOCUMENT-PATHS); and its role (#FEATURE-FILES).
   fn admit<'a>(
       file: &'a SourceFile,
       feature: Option<&'a str>,
       diagnostics: &mut Vec<Diagnostic>,
   ) -> Option<Admitted<'a>> {
       if !file.path.ends_with(".md") {
           diagnostics.push(rules::non_markdown_file(&file.path));
           return None;
       }
       let Ok(text) = std::str::from_utf8(&file.bytes) else {
           diagnostics.push(rules::not_utf8(&file.path));
           return None;
       };
       let (path, role) = match feature {
           Some(name) => {
               let below = file.path.strip_prefix("specs/").unwrap_or_default();
               let rest = below
                   .strip_prefix(name)
                   .and_then(|rest| rest.strip_prefix('/'))
                   .unwrap_or_default();
               let role = match rest {
                   "spec.md" => Role::Spec,
                   "tasks.md" => Role::Tasks,
                   _ => Role::Plain,
               };
               (below.strip_suffix(".md").unwrap_or(below).to_string(), role)
           }
           None => ("constitution".to_string(), Role::Constitution),
       };
       if !is_document_path(&path) {
           diagnostics.push(rules::document_path_refused(&file.path, &path));
           return None;
       }
       Some(Admitted {
           source: &file.path,
           path,
           feature,
           role,
           text,
       })
   }

   /// PROP-081 #LOWERED-DOCUMENT: of the admitted files whose document paths are
   /// equal when ASCII letters are compared without regard to case, the first in
   /// byte order of its source path keeps its document; each other one is
   /// reported and dropped. `admitted` is in byte order of the source paths.
   fn settle_collisions<'a>(
       admitted: Vec<Admitted<'a>>,
       diagnostics: &mut Vec<Diagnostic>,
   ) -> Vec<Admitted<'a>> {
       let mut kept: Vec<Admitted<'a>> = Vec::new();
       for file in admitted {
           if let Some(first) = kept
               .iter()
               .find(|earlier| earlier.path.eq_ignore_ascii_case(&file.path))
           {
               diagnostics.push(rules::path_collision(
                   file.source,
                   &file.path,
                   first.source,
                   &first.path,
               ));
               continue;
           }
           kept.push(file);
       }
       kept
   }
   ```
4. Create `crates/vibe-dialect/tests/speckit_spec_outline.rs` with exactly this text:
   ```rust
   //! spec.md becomes the document <feature>/spec with its title, preamble
   //! and outline sections (PROP-083 section 4).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#SPEC-DOCUMENT-PATH");

   use vibe_dialect::{
       Diagnostic, Lowered, LoweredDocument, LoweringRecipe, Severity, SourceFile, SourceTree,
       Space, recipe,
   };

   const SOURCE: &str = "specs/007-remember-me/spec.md";

   const SPEC: &str = concat!(
       "---\n",
       "title: draft\n",
       "---\n",
       "# Feature Specification: Remember me\n",
       "\n",
       "**Feature Branch**: `007-remember-me`\n",
       "**Created**: 2026-11-30\n",
       "**Status**: Draft\n",
       "\n",
       "## User Scenarios & Testing *(mandatory)*\n",
       "\n",
       "Stories come first.\n",
       "\n",
       "---\n",
       "\n",
       "### Overview\n",
       "\n",
       "- What happens when the cookie expires?\n",
       "\n",
       "#### Notes\n",
       "\n",
       "## Requirements *(mandatory)*\n",
       "\n",
       "### Notes on data\n",
       "\n",
       "- **Session**: a signed-in period.\n",
   );

   const SPEC_XML: &str = concat!(
       "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <title>Remember me</title>\n",
       "  <fence lang=\"yaml\">title: draft</fence>\n",
       "  <p>**Feature Branch**: `007-remember-me`\n",
       "**Created**: 2026-11-30\n",
       "**Status**: Draft</p>\n",
       "  <section title=\"User Scenarios &amp; Testing *(mandatory)*\">\n",
       "    <p>Stories come first.</p>\n",
       "    <section title=\"Overview\">\n",
       "      <list ordered=\"false\">\n",
       "        <item>What happens when the cookie expires?</item>\n",
       "      </list>\n",
       "      <fence lang=\"text\">#### Notes</fence>\n",
       "    </section>\n",
       "  </section>\n",
       "  <section title=\"Requirements *(mandatory)*\">\n",
       "    <section title=\"Notes on data\">\n",
       "      <list ordered=\"false\">\n",
       "        <item>**Session**: a signed-in period.</item>\n",
       "      </list>\n",
       "    </section>\n",
       "  </section>\n",
       "</spec>\n",
   );

   fn lower(files: &[(&str, &str)]) -> Lowered {
       let tree = SourceTree {
           files: files
               .iter()
               .map(|(path, text)| SourceFile {
                   path: (*path).to_string(),
                   bytes: text.as_bytes().to_vec(),
               })
               .collect(),
       };
       recipe("speckit", "1.4").expect("speckit/1.4 is registered").lower(&tree)
   }

   fn document<'a>(lowered: &'a Lowered, path: &str) -> &'a LoweredDocument {
       lowered
           .documents
           .iter()
           .find(|document| document.path == path)
           .expect("the document exists")
   }

   /// The XML of a lowered document, after checking that it reads back equal.
   fn xml(document: &LoweredDocument) -> String {
       let written = vibe_specdoc::to_xml(&document.doc);
       assert_eq!(vibe_specdoc::from_xml(&written).expect("lowered XML reads back"), document.doc);
       written
   }

   fn diagnostic(severity: Severity, code: &'static str, line: u32, message: &str) -> Diagnostic {
       Diagnostic {
           severity,
           code,
           message: message.to_string(),
           file: Some(SOURCE.to_string()),
           start_line: Some(line),
           end_line: Some(line),
           address: None,
           fix: None,
       }
   }

   #[test]
   fn the_spec_becomes_a_change_document_with_preamble_and_sections() {
       let lowered = lower(&[(SOURCE, SPEC)]);
       assert_eq!(lowered.documents.len(), 1);
       let spec = document(&lowered, "007-remember-me/spec");
       assert_eq!(spec.space, Space::Change);
       assert_eq!(spec.change.as_deref(), Some("007-remember-me"));
       assert_eq!(spec.source, SOURCE);
       assert_eq!(xml(spec), SPEC_XML);
       assert!(spec.units.is_empty());
       assert_eq!(
           lowered.diagnostics,
           vec![diagnostic(
               Severity::Info,
               "opaque-block",
               20,
               "a heading inside the body of a unit is kept verbatim as text",
           )]
       );
   }

   #[test]
   fn the_title_falls_back_to_the_feature_name() {
       let lowered = lower(&[
           ("specs/008-x/spec.md", "## A\n\ntext\n"),
           ("specs/009-y/spec.md", "# Login\n"),
       ]);
       assert_eq!(
           xml(document(&lowered, "008-x/spec")),
           concat!(
               "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
               "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
               "  <title>008-x</title>\n",
               "  <section title=\"A\">\n",
               "    <p>text</p>\n",
               "  </section>\n",
               "</spec>\n",
           )
       );
       assert_eq!(
           xml(document(&lowered, "009-y/spec")),
           concat!(
               "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
               "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
               "  <title>Login</title>\n",
               "</spec>\n",
           )
       );
       assert!(lowered.diagnostics.is_empty());
   }

   #[test]
   fn an_unclosed_fence_hides_a_heading_and_is_reported() {
       let source = "specs/003-z/spec.md";
       let lowered = lower(&[(source, "## A\n\n```\n### Edge Cases\n")]);
       let spec = document(&lowered, "003-z/spec");
       assert!(spec.units.is_empty());
       assert_eq!(
           xml(spec),
           concat!(
               "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
               "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
               "  <title>003-z</title>\n",
               "  <section title=\"A\">\n",
               "    <fence>### Edge Cases</fence>\n",
               "  </section>\n",
               "</spec>\n",
           )
       );
       assert_eq!(
           lowered.diagnostics,
           vec![Diagnostic {
               severity: Severity::Warning,
               code: "unsupported-construct",
               message: "the fence opened at line 3 is never closed; every later line of the file is its content".to_string(),
               file: Some(source.to_string()),
               start_line: Some(3),
               end_line: Some(4),
               address: None,
               fix: None,
           }]
       );
   }
   ```
5. Run the check (3 passed), then `cargo test -p vibe-dialect` (the tests of POLY-SPECKIT-SPEC-1 stay green), `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. In `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml` change `status="spec/done"` to `status="impl/done"` in exactly these opening tags (each occurs once): `<SPEC-DOCUMENT-PATH fact="true" status="spec/done">`, `<SPEC-TITLE fact="true" status="spec/done">`, `<SPEC-HEADER-LINES fact="true" status="spec/done">`, `<SEPARATOR-LINE fact="true" status="spec/done">`, `<RULE-UNCLOSED-REGION fact="true" status="spec/done">`. Change no other byte. Commit the Write list together.

**Not in this entry.** The plain units (POLY-SPECKIT-SPEC-5), user stories and acceptance scenarios (POLY-SPECKIT-SPEC-3), requirement and criterion items (POLY-SPECKIT-SPEC-4), construct lines (POLY-SPECKIT-RULES-1), plain documents, tasks and the constitution (their own entries), questions, and any regular expression.

Entries that write `crates/vibe-dialect/src/speckit/mod.rs`, `crates/vibe-dialect/src/speckit/body.rs`, `crates/vibe-dialect/src/speckit/spec.rs` or `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml` run one after another.
