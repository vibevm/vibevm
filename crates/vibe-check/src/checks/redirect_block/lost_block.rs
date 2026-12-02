//! A managed block that should be there and is gone (PROP-085 §2).
//!
//! Out of line from [`super`] along its own seam: the parent cell judges the
//! marker lines a file holds, while this half asks whether the project owes
//! the file a block at all. That is a question about the boot directory, and
//! it is answered by the generator's own resolver rather than by a second
//! copy of its rule.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-085#LOST-BLOCK-FINDING");

use std::path::{Path, PathBuf};

use specmark::spec;

use crate::{CheckId, CheckReport, Finding, Severity};

/// Whether the project has a compiled static lane: exactly one of
/// `STATIC.md` and `STATIC.xml` in the boot directory. Both present is the
/// `boot_directory` cell's finding, so it counts as no lane here.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-085#COMPILED-LANE-TEST")]
pub(super) fn has_compiled_lane(project_root: &Path) -> bool {
    matches!(
        vibe_workspace::boot_artifacts::resolve_static_path(project_root),
        Ok(Some(_))
    )
}

/// Report the instruction file `name` when it has no `<vibevm>` marker line
/// although the project has a compiled lane. A file with any marker line is
/// well formed or malformed, never lost; without a lane nothing is reported.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-085#LOST-BLOCK-CONDITION")]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-085#LOST-BLOCK-FINDING")]
#[spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-085#LOST-BLOCK-NOT-REPORTED-WITHOUT-A-LANE"
)]
pub(super) fn report_lost_block(
    name: &str,
    content: &str,
    compiled_lane: bool,
    report: &mut CheckReport,
) {
    if !compiled_lane || has_marker_line(content) {
        return;
    }
    report.push(Finding {
        check: CheckId::RedirectBlock,
        severity: Severity::Error,
        path: Some(PathBuf::from(name)),
        line: None,
        column: None,
        field: None,
        package: None,
        message: format!(
            "`{name}` has no <vibevm> block although this project has a compiled boot \
             lane; run `vibe reinstall`"
        ),
        why: None,
        fix: Some("run vibe reinstall".to_owned()),
    });
}

/// Whether any line of `content`, trimmed, is a `<vibevm>` or `</vibevm>`
/// marker: the line rule of `locate_block` (PROP-012 §2.2).
fn has_marker_line(content: &str) -> bool {
    content
        .lines()
        .any(|line| matches!(line.trim(), "<vibevm>" | "</vibevm>"))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use tempfile::tempdir;
    use vibe_workspace::boot_artifacts::{STATIC_FILE, STATIC_XML_FILE};

    use crate::test_support::{opts, write_minimal_project};
    use crate::{CheckId, Finding, Severity, check_project};

    const HAND_WRITTEN: &str = "# My notes\n\nOnly hand-written text.\n";

    /// Every finding of the `redirect_block` cell for the project at `root`.
    fn redirect_findings(root: &Path) -> Vec<Finding> {
        check_project(root, &opts())
            .findings
            .into_iter()
            .filter(|finding| finding.check == CheckId::RedirectBlock)
            .collect()
    }

    /// Write the generated static-lane file `name` into the boot directory.
    fn write_static(root: &Path, name: &str) {
        let boot = root.join(vibe_core::layout::current_boot_dir());
        fs::create_dir_all(&boot).unwrap();
        fs::write(boot.join(name), "# compiled lane\n").unwrap();
    }

    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-085#LOST-BLOCK-FINDING")]
    fn a_file_without_markers_under_a_compiled_lane_is_an_error() {
        let project = tempdir().unwrap();
        write_minimal_project(project.path());
        write_static(project.path(), STATIC_FILE);
        fs::write(project.path().join("CLAUDE.md"), HAND_WRITTEN).unwrap();

        let found = redirect_findings(project.path());
        assert_eq!(found.len(), 1, "got: {found:?}");
        assert_eq!(found[0].severity, Severity::Error);
        assert_eq!(found[0].path, Some(PathBuf::from("CLAUDE.md")));
        assert_eq!(found[0].line, None);
        assert_eq!(
            found[0].message,
            "`CLAUDE.md` has no <vibevm> block although this project has a compiled boot lane; run `vibe reinstall`"
        );
        assert_eq!(found[0].fix.as_deref(), Some("run vibe reinstall"));
    }

    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-085#LOST-BLOCK-CONDITION")]
    fn every_lost_file_is_reported_and_an_absent_file_is_not() {
        let project = tempdir().unwrap();
        write_minimal_project(project.path());
        write_static(project.path(), STATIC_XML_FILE);
        fs::write(project.path().join("AGENTS.md"), HAND_WRITTEN).unwrap();
        fs::write(project.path().join("GEMINI.md"), HAND_WRITTEN).unwrap();

        let found = redirect_findings(project.path());
        let paths: Vec<Option<PathBuf>> = found.iter().map(|f| f.path.clone()).collect();
        assert_eq!(
            paths,
            vec![
                Some(PathBuf::from("AGENTS.md")),
                Some(PathBuf::from("GEMINI.md"))
            ],
            "got: {found:?}"
        );
        assert!(found.iter().all(|f| f.severity == Severity::Error));
    }

    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-085#LOST-BLOCK-CONDITION")]
    fn a_file_with_a_marker_line_is_never_lost() {
        let project = tempdir().unwrap();
        write_minimal_project(project.path());
        write_static(project.path(), STATIC_FILE);
        fs::write(
            project.path().join("CLAUDE.md"),
            "# Mine\n\n<vibevm>\nrouter\n</vibevm>\n",
        )
        .unwrap();
        fs::write(project.path().join("AGENTS.md"), "<vibevm>\nno closer\n").unwrap();

        let found = redirect_findings(project.path());
        assert_eq!(found.len(), 1, "got: {found:?}");
        assert_eq!(found[0].path, Some(PathBuf::from("AGENTS.md")));
        assert!(
            found[0].message.contains("has a malformed <vibevm> block"),
            "{}",
            found[0].message
        );
    }

    #[test]
    #[specmark::verifies(
        "spec://org.vibevm.core/vibevm/common/PROP-085#LOST-BLOCK-NOT-REPORTED-WITHOUT-A-LANE"
    )]
    fn no_compiled_lane_means_no_lost_block_finding() {
        let project = tempdir().unwrap();
        write_minimal_project(project.path());
        fs::write(project.path().join("CLAUDE.md"), HAND_WRITTEN).unwrap();
        assert!(redirect_findings(project.path()).is_empty());

        // Both lane files is the boot_directory cell's finding, not this one.
        write_static(project.path(), STATIC_FILE);
        write_static(project.path(), STATIC_XML_FILE);
        assert!(redirect_findings(project.path()).is_empty());
    }
}
