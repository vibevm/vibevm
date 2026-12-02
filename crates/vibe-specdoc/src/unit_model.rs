//! Whether a document uses the PROP-078 unit model: the section
//! attributes and relations that the Markdown form cannot spell.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#MARKDOWN-FORM-UNSUPPORTED");

use specmark::spec;

use crate::doc::{Section, SpecDoc};

/// The refusal code of a conversion or a materialisation into a form
/// that cannot spell the unit model (PROP-078 ##MARKDOWN-FORM-UNSUPPORTED).
pub const UNSUPPORTED_TARGET_FORMAT: &str = "unsupported-target-format";

/// The text that follows [`UNSUPPORTED_TARGET_FORMAT`] in such a refusal.
pub const MARKDOWN_HAS_NO_UNIT_MODEL: &str = "the Markdown form has no spelling for kind, key, label or relates — keep this document in XML (spec://org.vibevm.core/vibevm/common/PROP-078#MARKDOWN-FORM-UNSUPPORTED)";

/// Whether any section of `doc`, at any depth, has a kind, a key, a
/// label or at least one relation (PROP-078 ##MARKDOWN-FORM-UNSUPPORTED).
/// Such a document has no Markdown spelling, so conversion to Markdown
/// refuses it.
///
/// ```
/// use vibe_specdoc::{from_xml, has_model_attributes};
///
/// let plain = "<spec xmlns=\"https://vibevm.org/spec/1\">\n  <R title=\"R\"/>\n</spec>\n";
/// let kinded = "<spec xmlns=\"https://vibevm.org/spec/1\">\n  <R title=\"R\" kind=\"req\"/>\n</spec>\n";
/// assert!(!has_model_attributes(&from_xml(plain).unwrap()));
/// assert!(has_model_attributes(&from_xml(kinded).unwrap()));
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#MARKDOWN-FORM-UNSUPPORTED")]
pub fn has_model_attributes(doc: &SpecDoc) -> bool {
    doc.sections.iter().any(section_has_model_attributes)
}

fn section_has_model_attributes(section: &Section) -> bool {
    section.kind.is_some()
        || section.key.is_some()
        || section.label.is_some()
        || !section.relations.is_empty()
        || section.sections.iter().any(section_has_model_attributes)
}
