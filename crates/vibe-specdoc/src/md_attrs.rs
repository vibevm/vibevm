specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-090#HEADING-BRACE-BLOCK-GRAMMAR");

use crate::doc::Section;

pub(crate) fn heading_suffix(s: &Section) -> String {
    s.id.as_ref()
        .map_or_else(String::new, |id| format!(" {{#{id}}}"))
}
