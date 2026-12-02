specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-COMMENT-LOSS");

use super::{observe_annotated_xml, xml_comment_spans};
use crate::{Error, to_xml};
use specmark::spec;

/// Format retained spec XML and report the 1-based opening line of each
/// discarded XML comment, including repeated occurrences on the same line.
/// ```
/// let input = "<spec xmlns=\"https://vibevm.org/spec/1\">\n<!-- note --></spec>";
/// let (xml, lines) = vibe_specdoc::xml_format_observation(input)?;
/// assert_eq!(lines, [2]);
/// assert!(vibe_specdoc::xml_comment_spans(&xml).next().is_none());
/// # Ok::<(), vibe_specdoc::Error>(())
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-COMMENT-LOSS")]
pub fn xml_format_observation(input: &str) -> crate::Result<(String, Vec<usize>)> {
    let bytes = input.as_bytes();
    let (mut cursor, mut line) = (0, 1);
    let mut line_at = |offset| {
        while cursor < offset {
            match bytes[cursor] {
                b'\r' => line += 1,
                b'\n' if cursor == 0 || bytes[cursor - 1] != b'\r' => line += 1,
                _ => {}
            }
            cursor += 1;
        }
        line
    };
    let mut lines = Vec::new();
    for token in xml_comment_spans(input) {
        match token {
            Ok(span) => lines.push(line_at(span.start)),
            Err(err) => return Err(Error::at(line_at(err.offset), err.message)),
        }
    }

    let (doc, input_events) = observe_annotated_xml(input)?;
    let output = to_xml(&doc);
    let (_, output_events) = observe_annotated_xml(&output)?;
    // Semantic events cover only c1; ordinary comments have only a span.
    // With a comment-free writer the full span inventory is the loss list.
    if !output_events.is_empty() || input_events.len() > lines.len() {
        return Err(Error::at(0, "inconsistent XML format comment inventory"));
    }
    Ok((output, lines))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Block;

    #[test]
    #[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-COMMENT-LOSS")]
    fn foundation_fmt_comment_occurrences() -> crate::Result<()> {
        let input = r#"<spec xmlns="https://vibevm.org/spec/1">
<!--same-->
<!--same--><!--same-->
<!-- vibe:c1 embed: x -->
<p>&lt;!--same--&gt;</p>
</spec>"#;
        let (output, lines) = xml_format_observation(input)?;
        assert_eq!(lines, [2, 3, 3, 4]);
        assert!(xml_comment_spans(&output).next().is_none());
        let (doc, events) = observe_annotated_xml(&output)?;
        assert!(events.is_empty());
        assert!(
            matches!(&doc.preamble[0].block, Block::Paragraph(unit) if unit.text == "<!--same-->")
        );
        Ok(())
    }

    #[test]
    #[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-COMMENT-LOSS")]
    fn foundation_fmt_comment_occurrences_mixed_endings() -> crate::Result<()> {
        let input = concat!(
            "<spec xmlns=\"https://vibevm.org/spec/1\">\r<!--x--><!--x-->",
            "\r\n<!--x--><!--x-->\n<fence><![CDATA[<!--x-->]]></fence></spec>"
        );
        assert_eq!(xml_format_observation(input)?.1, [2, 2, 3, 3]);
        Ok(())
    }

    #[test]
    #[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-COMMENT-LOSS")]
    fn foundation_fmt_comment_occurrences_scan_error() {
        // The unknown element must not mask the later lexical failure.
        let input = "<spec xmlns=\"https://vibevm.org/spec/1\">\r\n<unknown>界界</unknown>\r<!--x-->\n<!--unfinished";
        assert_eq!(xml_format_observation(input).unwrap_err().line, 4);
    }
}
