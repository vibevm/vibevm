//! # vibe-specdoc — the PROP-045 pivot: one document IR, two frontends,
//! two backends
//!
//! Every spec-source format is a frontend (parse into
//! [`doc::SpecDoc`]) or a backend (emit from it); conversion between
//! formats is always parse → pivot → emit, never direct text rewriting
//! (PROP-045 ##PIVOT-MODEL). This crate owns the IR and all four edges:
//!
//! * [`from_markdown`] — an ADAPTER over `progress-core`'s own scanner
//!   (`parse_document`), not a fifth Markdown parser: it re-uses that
//!   crate's blocks, facts, markers and fence bindings and rebuilds
//!   section/block structure over them.
//! * [`from_xml`] — the closed-dialect XML reader (quick-xml); a foreign
//!   element, attribute, DTD, PI or entity is a loud error with a line
//!   and position, never a silent skip (##XML-DIALECT-IS-THE-MD-SUBSET).
//! * [`to_xml`] — the deterministic dialect writer (2-space indents, `\n`
//!   newlines, fixed attribute order); `from_xml(to_xml(d)) == d` for
//!   every document, so XML→IR→XML is byte-idempotent.
//! * [`to_markdown`] — the MD backend: nested sections → ATX headings
//!   with `{#id}`, facts → `@fact:<ID> … @status:<stage>/<state>` units,
//!   fences/tables/quotes/lists in their MD forms, `@fact/code:` + fence
//!   for typed facts.
//! * [`load_spec_text`] — the consumers' one dispatch (PROP-045
//!   ##PROJECTION-READ): `.md` verbatim, `.xml` as its canonical MD
//!   projection, with the [`SourceKind`] that marks projection-relative
//!   diagnostics; [`project_spec_text`] is its pure sibling for a caller
//!   that already owns the raw text; beside them, the
//!   one-document-one-form pair-collision law ([`pair_collisions_in`],
//!   [`discover_pair_collision`]).
//!
//! Native XML and Markdown share a pivot, but not every XML document has a
//! Markdown spelling. Use [`convert`] for a migration verdict; a read-only
//! projection does not check the reverse trip.
//! Inline content stays Markdown (##INLINE-STAYS-MARKDOWN): the pivot does
//! not model inline grammar, and unit text round-trips verbatim.
//!
//! ## The documentation genre — one reopening, by the reader's choice
//!
//! Exactly one consumer needs what Markdown cannot say: documentation
//! packages, which carry verifiable examples with their golden output,
//! live citations of specification rules, generated references, call-outs,
//! figures and agent prompts. PROP-045 §7 therefore gives the dialect a
//! SECOND, additive vocabulary for that genre rather than widening the
//! first one:
//!
//! * [`doc::Vocabulary`] selects the element set, and it is a parameter of
//!   the READER — [`from_xml_with`], [`load_spec_text_with`],
//!   [`project_spec_text_with`], [`convert_with`]. A document declares
//!   nothing; the mapping «package kind `doc` → the genre» belongs to the
//!   caller, since the pivot knows no `PackageKind` (separability).
//! * The spec vocabulary is unchanged and stays the default, so every
//!   existing caller keeps its contract to the byte, and a documentation
//!   element met there is a loud, genre-naming refusal.
//! * `when` is a property of the SLOT ([`doc::BlockNode`]), not of a block
//!   kind, so one condition rule covers a paragraph and an `example` alike.
//! * The genre's Markdown projection is ONE WAY by law: authoring
//!   documentation is XML only, and [`from_markdown`] is not widened —
//!   the Markdown block kinds are closed in progress-core.
//!
//! ```
//! use vibe_specdoc::{from_markdown, to_xml, from_xml, to_markdown};
//!
//! let md = "# T {#t}\n\n<status stage=\"spec\" state=\"done\"/>\n\n\
//!           @fact:ONLY One claim. @status:impl/done\n";
//! let ir = from_markdown(md).expect("parses");
//! let xml = to_xml(&ir);
//! // XML → IR → XML is byte-idempotent, and the IR survives the trip.
//! assert_eq!(to_xml(&from_xml(&xml).unwrap()), xml);
//! assert_eq!(from_xml(&xml).unwrap(), ir);
//! assert!(to_markdown(&ir).contains("@fact:ONLY"));
//! ```
//!
//! Separability follows progress-core's own law: this crate depends on no
//! vibevm subsystem — only on `progress-core` (the scanner and the status
//! vocabulary), `quick-xml`, and the explicitly selected ordinary CommonMark
//! data grammar in [`commonmark`]. Native `from_markdown` remains unchanged.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-045#root");

pub mod commonmark;
pub mod compose;
pub mod dialect_fragment;
pub mod doc;
pub mod load;
pub mod names;
pub mod xml_data;

mod annotated;
mod convert;
pub use annotated::{
    AnnotatedMarkdown, MarkdownComment, MarkdownCommentPlacement, project_annotated_xml_to_markdown,
};
pub use annotated::{AnnotatedXml, SourceComment, from_markdown_annotated};
mod md_attrs;
mod md_in;
mod md_out;
mod unit_digest;
mod unit_model;
mod xml_annotations;
mod xml_blocks;
mod xml_comment;
mod xml_doc;
mod xml_doc_callouts;
mod xml_doc_citations;
mod xml_doc_verbatim;
mod xml_facts;
mod xml_in;
mod xml_in_descent;
mod xml_in_ids;
mod xml_out;
mod xml_out_emit;
mod xml_positions;
pub use xml_annotations::{
    GeneratedXmlComment, SemanticComment, SemanticPosition, generated_xml_comments,
    observe_annotated_xml, xml_format_observation,
};
pub use xml_annotations::{XmlCommentScanError, XmlCommentSpan, xml_comment_spans};
mod xml_support;

#[cfg(test)]
mod compose_tests;
#[cfg(test)]
mod convert_tests;
#[cfg(test)]
mod dialect_fragment_tests;
#[cfg(test)]
mod md_in_tests;
#[cfg(test)]
mod unit_digest_tests;
#[cfg(test)]
mod unit_model_tests;
#[cfg(test)]
mod unit_rules_tests;
#[cfg(test)]
mod xml_comment_tests;
#[cfg(test)]
mod xml_doc_element_tests;
#[cfg(test)]
mod xml_doc_markdown_tests;
#[cfg(test)]
mod xml_doc_tests;
#[cfg(test)]
mod xml_in_tests;
#[cfg(test)]
mod xml_model_tests;
#[cfg(test)]
mod xml_out_tests;
#[cfg(test)]
mod xml_relates_tests;

pub use compose::{
    ComposeError, ComposeLayer, ComposePlan, ComposeStrategy, LayerDisposition, LayerPlan,
    LineEnding, PlaceholderMatch, SectionMatch, compose, compose_plan,
};
pub use convert::{Conversion, Direction, convert, convert_with};
pub use doc::{Relation, RelationVerb, UnitKind, Vocabulary, is_unit_key, is_unit_label};
pub use load::{
    LoadError, PROJECTION_NOTICE, PairCollision, SourceKind, discover_pair_collision,
    is_spec_source, load_spec_text, load_spec_text_with, pair_collisions_in, project_spec_text,
    project_spec_text_with,
};
pub use md_in::from_markdown;
pub use md_out::to_markdown;
pub use unit_digest::unit_digest;
pub use unit_model::{
    UNSUPPORTED_TARGET_FORMAT, UnitRule, UnitRuleViolation, has_model_attributes,
    unit_rule_violations,
};
pub use xml_comment::{
    XmlCommentCodecError, decode_generated_xml_comment, decode_generated_xml_comment_payload,
    encode_generated_xml_comment, frame_generated_xml_comment,
};
pub use xml_in::{from_xml, from_xml_with};
pub use xml_out::{section_xml, to_xml};

/// Versioned deterministic-converter identity recorded in every transformed
/// dependency slot. Bump only when identical source may intentionally emit
/// different canonical bytes.
pub const CONVERTER_RECIPE: &str = "specdoc/5";

use specmark::spec;
use std::fmt;

/// A parse or emit failure. Every dialect violation carries the 1-based
/// source line (0 when the failure has no position) and names the offending
/// construct in the message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// 1-based line in the source text; 0 when positionless.
    pub line: usize,
    pub message: String,
}

impl Error {
    /// A positioned error.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-045#root")]
    pub fn at(line: usize, message: impl Into<String>) -> Error {
        Error {
            line,
            message: message.into(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line == 0 {
            f.write_str(&self.message)
        } else {
            write!(f, "line {}: {}", self.line, self.message)
        }
    }
}

impl std::error::Error for Error {}

/// The crate's result type.
pub type Result<T> = std::result::Result<T, Error>;
