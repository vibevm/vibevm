//! Another tool's block markers in a harness file (PROP-085 §3).
//!
//! Out of line from [`super`] along its own seam: the parent cell judges
//! vibe's own `<vibevm>` markers, while this half reads the markers of a
//! neighbour tool, which vibe never writes, and warns before that tool acts
//! on a broken pair.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-085#NEIGHBOUR-UNPAIRED-FINDING");

use std::path::PathBuf;

use specmark::spec;

use crate::{CheckId, CheckReport, Finding, Severity};

/// The known neighbours, opening marker first: Spec Kit, then OpenSpec. The
/// list is closed; a pair joins it only by an amendment of PROP-085
/// `#KNOWN-NEIGHBOUR-MARKERS`.
const NEIGHBOUR_MARKERS: [(&str, &str); 2] = [
    ("<!-- SPECKIT START -->", "<!-- SPECKIT END -->"),
    ("<!-- OPENSPEC:START -->", "<!-- OPENSPEC:END -->"),
];

/// Report every known pair that is unpaired in the instruction file `name`.
/// A pair is in order when both counts are 0, or both are 1 and the opening
/// line comes first; every other case is one Warning at the first line of
/// the marker it names.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-085#KNOWN-NEIGHBOUR-MARKERS")]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-085#NEIGHBOUR-UNPAIRED-CONDITION")]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-085#NEIGHBOUR-UNPAIRED-FINDING")]
pub(super) fn report_unpaired_neighbours(name: &str, content: &str, report: &mut CheckReport) {
    for (opening, closing) in NEIGHBOUR_MARKERS {
        let opens = marker_lines(content, opening);
        let closes = marker_lines(content, closing);
        let in_order = match (opens.as_slice(), closes.as_slice()) {
            ([], []) => true,
            ([open], [close]) => open < close,
            _ => false,
        };
        if in_order {
            continue;
        }
        let (marker, lines) = if closes.len() > opens.len() {
            (closing, &closes)
        } else {
            (opening, &opens)
        };
        report.push(Finding {
            check: CheckId::RedirectBlock,
            severity: Severity::Warning,
            path: Some(PathBuf::from(name)),
            line: lines.first().copied(),
            column: None,
            field: None,
            package: None,
            message: format!(
                "`{name}` holds an unpaired `{marker}` of another tool; that tool may \
                 overwrite text outside its block on its next update"
            ),
            why: None,
            fix: Some("restore the missing marker or remove the remaining one".to_owned()),
        });
    }
}

/// The 1-based numbers of the lines of `content` whose trimmed text equals
/// `marker` exactly. A marker inside a longer line is not a marker line, and
/// a fenced code block is not treated specially: the line rule `locate_block`
/// applies to vibe's own markers.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-085#NEIGHBOUR-MATCHING-RULE")]
fn marker_lines(content: &str, marker: &str) -> Vec<usize> {
    content
        .lines()
        .enumerate()
        .filter(|(_, line)| line.trim() == marker)
        .map(|(index, _)| index + 1)
        .collect()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use tempfile::{TempDir, tempdir};

    use crate::test_support::{opts, write_minimal_project};
    use crate::{CheckId, Finding, Severity, check_project};

    /// Every finding of the `redirect_block` cell for the project at `root`.
    fn redirect_findings(root: &Path) -> Vec<Finding> {
        check_project(root, &opts())
            .findings
            .into_iter()
            .filter(|finding| finding.check == CheckId::RedirectBlock)
            .collect()
    }

    /// The Warnings among [`redirect_findings`].
    fn neighbour_warnings(root: &Path) -> Vec<Finding> {
        redirect_findings(root)
            .into_iter()
            .filter(|finding| finding.severity == Severity::Warning)
            .collect()
    }

    /// A minimal clean project whose instruction file `name` holds `content`.
    fn project_with(name: &str, content: &str) -> TempDir {
        let project = tempdir().unwrap();
        write_minimal_project(project.path());
        fs::write(project.path().join(name), content).unwrap();
        project
    }

    #[test]
    #[specmark::verifies(
        "spec://org.vibevm.core/vibevm/common/PROP-085#NEIGHBOUR-UNPAIRED-FINDING"
    )]
    fn an_end_marker_without_its_start_is_a_warning_at_its_line() {
        // The example of PROP-085 §3: the end marker on line 40, no start marker.
        let mut content = "Hand-written line.\n".repeat(39);
        content.push_str("<!-- SPECKIT END -->\n");
        let project = project_with("AGENTS.md", &content);

        let found = neighbour_warnings(project.path());
        assert_eq!(found.len(), 1, "got: {found:?}");
        assert_eq!(found[0].path, Some(PathBuf::from("AGENTS.md")));
        assert_eq!(found[0].line, Some(40));
        assert_eq!(
            found[0].message,
            "`AGENTS.md` holds an unpaired `<!-- SPECKIT END -->` of another tool; that tool may overwrite text outside its block on its next update"
        );
        assert_eq!(
            found[0].fix.as_deref(),
            Some("restore the missing marker or remove the remaining one")
        );
    }

    #[test]
    #[specmark::verifies(
        "spec://org.vibevm.core/vibevm/common/PROP-085#NEIGHBOUR-UNPAIRED-FINDING"
    )]
    fn a_start_marker_without_its_end_names_the_start() {
        let project = project_with(
            "CLAUDE.md",
            "# Mine\n\n<vibevm>\nrouter\n</vibevm>\n\n<!-- OPENSPEC:START -->\nold instructions\n",
        );

        let found = neighbour_warnings(project.path());
        assert_eq!(found.len(), 1, "got: {found:?}");
        assert_eq!(found[0].path, Some(PathBuf::from("CLAUDE.md")));
        assert_eq!(found[0].line, Some(7));
        assert_eq!(
            found[0].message,
            "`CLAUDE.md` holds an unpaired `<!-- OPENSPEC:START -->` of another tool; that tool may overwrite text outside its block on its next update"
        );
    }

    #[test]
    #[specmark::verifies(
        "spec://org.vibevm.core/vibevm/common/PROP-085#NEIGHBOUR-UNPAIRED-CONDITION"
    )]
    fn a_pair_in_order_is_silent_and_a_reversed_pair_is_not() {
        let project = project_with(
            "GEMINI.md",
            "<!-- SPECKIT START -->\nplan\n<!-- SPECKIT END -->\n",
        );
        assert!(neighbour_warnings(project.path()).is_empty());

        fs::write(
            project.path().join("GEMINI.md"),
            "<!-- SPECKIT END -->\nplan\n<!-- SPECKIT START -->\n",
        )
        .unwrap();
        let found = neighbour_warnings(project.path());
        assert_eq!(found.len(), 1, "got: {found:?}");
        assert_eq!(found[0].line, Some(3));
        assert!(
            found[0]
                .message
                .contains("unpaired `<!-- SPECKIT START -->`"),
            "{}",
            found[0].message
        );
    }

    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-085#NEIGHBOUR-MATCHING-RULE")]
    fn only_whole_trimmed_case_sensitive_lines_are_markers() {
        let project = project_with(
            "CLAUDE.md",
            "see <!-- SPECKIT END --> here\n<!-- speckit end -->\n",
        );
        assert!(neighbour_warnings(project.path()).is_empty());

        fs::write(
            project.path().join("CLAUDE.md"),
            "   <!-- SPECKIT END -->   \n~~~\n<!-- OPENSPEC:END -->\n~~~\n",
        )
        .unwrap();
        let found = neighbour_warnings(project.path());
        let lines: Vec<Option<usize>> = found.iter().map(|f| f.line).collect();
        assert_eq!(lines, vec![Some(1), Some(3)], "got: {found:?}");
        assert!(found[0].message.contains("`<!-- SPECKIT END -->`"));
        assert!(found[1].message.contains("`<!-- OPENSPEC:END -->`"));
    }

    #[test]
    #[specmark::verifies(
        "spec://org.vibevm.core/vibevm/common/PROP-085#NEIGHBOUR-UNPAIRED-CONDITION"
    )]
    fn extra_markers_name_the_side_that_has_more() {
        let project = project_with(
            "AGENTS.md",
            "<!-- SPECKIT START -->\nx\n<!-- SPECKIT START -->\n<!-- SPECKIT END -->\n",
        );
        fs::write(
            project.path().join("GEMINI.md"),
            "<!-- OPENSPEC:START -->\n<!-- OPENSPEC:END -->\n<!-- OPENSPEC:END -->\n",
        )
        .unwrap();

        let found = neighbour_warnings(project.path());
        assert_eq!(found.len(), 2, "got: {found:?}");
        assert_eq!(found[0].path, Some(PathBuf::from("AGENTS.md")));
        assert_eq!(found[0].line, Some(1));
        assert!(found[0].message.contains("`<!-- SPECKIT START -->`"));
        assert_eq!(found[1].path, Some(PathBuf::from("GEMINI.md")));
        assert_eq!(found[1].line, Some(2));
        assert!(found[1].message.contains("`<!-- OPENSPEC:END -->`"));
    }

    #[test]
    #[specmark::verifies(
        "spec://org.vibevm.core/vibevm/common/PROP-085#NEIGHBOUR-UNPAIRED-FINDING"
    )]
    fn a_malformed_vibevm_block_does_not_hide_a_neighbour_warning() {
        let project = project_with(
            "CLAUDE.md",
            "<vibevm>\na\n</vibevm>\n<vibevm>\nb\n</vibevm>\n<!-- SPECKIT START -->\n",
        );

        let found = redirect_findings(project.path());
        assert_eq!(found.len(), 2, "got: {found:?}");
        assert_eq!(found[0].severity, Severity::Warning);
        assert_eq!(found[0].line, Some(7));
        assert_eq!(found[1].severity, Severity::Error);
        assert!(
            found[1].message.contains("has a malformed <vibevm> block"),
            "{}",
            found[1].message
        );
    }
}
