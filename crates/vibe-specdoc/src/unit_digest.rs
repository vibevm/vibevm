//! The unit digest of PROP-078: one stable hash of one section, its
//! attributes, status, relations, blocks and child sections.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-DIGEST");

use sha2::{Digest, Sha256};
use specmark::spec;

use crate::doc::Section;

/// The 19 ASCII bytes that open every unit digest's input.
const DOMAIN: &[u8] = b"vibe-unit-digest-v1";

/// `sha256:` and 64 lowercase hex digits over `vibe-unit-digest-v1`, one
/// NUL byte, and the XML the writer emits for `section` alone at depth 0
/// (PROP-078 ##UNIT-DIGEST). Pure: equal sections give equal digests.
///
/// ```
/// use vibe_specdoc::{from_xml, unit_digest};
///
/// let xml = "<spec xmlns=\"https://vibevm.org/spec/1\">\n  <R title=\"R\" kind=\"req\"/>\n</spec>\n";
/// let doc = from_xml(xml).unwrap();
/// let digest = unit_digest(&doc.sections[0]);
/// assert!(digest.starts_with("sha256:"));
/// assert_eq!(digest.len(), 71);
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-DIGEST")]
pub fn unit_digest(section: &Section) -> String {
    let mut hasher = Sha256::new();
    hasher.update(DOMAIN);
    hasher.update([0u8]);
    hasher.update(crate::xml_out::section_bytes(section));
    format!("sha256:{:x}", hasher.finalize())
}
