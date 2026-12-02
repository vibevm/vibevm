//! The `vibe_directory` cell (PROP-085 §4), driven through the `Check` seam
//! and through `check_project` against on-disk fixture trees.

specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-085#EXISTING-PROJECT-IGNORED-SKILLS-FINDING"
);

use std::fs;
use std::path::{Path, PathBuf};

use tempfile::{TempDir, tempdir};
use vibe_check::{
    Check, CheckId, CheckOptions, CheckReport, Finding, Severity, VibeDirectoryCheck, all_checks,
    check_project,
};

const ROOT_MESSAGE: &str = "`.vibe/skills/` holds another agent's skills but the root .gitignore ignores all of .vibe/; replace the line `/.vibe/` by `/.vibe/*` and `!/.vibe/skills/`";
const INNER_MESSAGE: &str = "`.vibe/.gitignore` ignores `skills/`, which holds another agent's skills; add the lines `!skills/` and `!skills/**`";

/// Write `text` to `relative` below `root`, creating parent directories.
fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// The findings of the cell alone, through the seam.
fn run(root: &Path) -> Vec<Finding> {
    let mut report = CheckReport::default();
    VibeDirectoryCheck.run(root, &CheckOptions::default(), &mut report);
    report.findings
}

/// A project as an older `vibe init` wrote it, plus one foreign skill.
fn old_project_with_a_skill() -> TempDir {
    let project = tempdir().unwrap();
    write(
        project.path(),
        ".gitignore",
        "# vibevm cache (per-project, should never be committed)\n/.vibe/\n",
    );
    write(project.path(), ".vibe/.gitignore", "*\n");
    write(
        project.path(),
        ".vibe/skills/speckit-plan/SKILL.md",
        "# plan\n",
    );
    project
}

#[test]
#[specmark::verifies(
    "spec://org.vibevm.core/vibevm/common/PROP-085#EXISTING-PROJECT-IGNORED-SKILLS-FINDING"
)]
fn an_old_project_with_foreign_skills_gets_both_warnings() {
    let project = old_project_with_a_skill();
    let found = run(project.path());
    assert_eq!(found.len(), 2, "got: {found:?}");
    assert_eq!(found[0].check, CheckId::VibeDirectory);
    assert_eq!(found[0].severity, Severity::Warning);
    assert_eq!(found[0].path, Some(PathBuf::from(".gitignore")));
    assert_eq!(found[0].line, Some(2));
    assert_eq!(found[0].message, ROOT_MESSAGE);
    assert_eq!(found[1].check, CheckId::VibeDirectory);
    assert_eq!(found[1].severity, Severity::Warning);
    assert_eq!(found[1].path, Some(PathBuf::from(".vibe/.gitignore")));
    assert_eq!(found[1].line, Some(1));
    assert_eq!(found[1].message, INNER_MESSAGE);
}

#[test]
#[specmark::verifies(
    "spec://org.vibevm.core/vibevm/common/PROP-085#EXISTING-PROJECT-INNER-GITIGNORE-FINDING"
)]
fn the_two_warnings_are_independent() {
    // The root file is already fixed, the inner one is not.
    let project = old_project_with_a_skill();
    write(project.path(), ".gitignore", "/.vibe/*\n!/.vibe/skills/\n");
    let found = run(project.path());
    assert_eq!(found.len(), 1, "got: {found:?}");
    assert_eq!(found[0].path, Some(PathBuf::from(".vibe/.gitignore")));
    assert_eq!(found[0].message, INNER_MESSAGE);

    // The inner file is fixed; the root one still ignores .vibe/ on line 3.
    let project = old_project_with_a_skill();
    write(project.path(), ".gitignore", "# a\n# b\n  /.vibe/  \n");
    write(
        project.path(),
        ".vibe/.gitignore",
        "*\n!skills/\n!skills/**\n",
    );
    let found = run(project.path());
    assert_eq!(found.len(), 1, "got: {found:?}");
    assert_eq!(found[0].path, Some(PathBuf::from(".gitignore")));
    assert_eq!(found[0].line, Some(3));
    assert_eq!(found[0].message, ROOT_MESSAGE);
}

#[test]
#[specmark::verifies(
    "spec://org.vibevm.core/vibevm/common/PROP-085#EXISTING-PROJECT-IGNORED-SKILLS-FINDING"
)]
fn new_patterns_or_no_skills_are_silent() {
    // The patterns vibe init writes since PROP-085.
    let project = old_project_with_a_skill();
    write(project.path(), ".gitignore", "/.vibe/*\n!/.vibe/skills/\n");
    write(
        project.path(),
        ".vibe/.gitignore",
        "*\n!skills/\n!skills/**\n",
    );
    assert!(run(project.path()).is_empty());

    // The old patterns, but `.vibe/skills/` absent, then present and empty.
    let project = tempdir().unwrap();
    write(project.path(), ".gitignore", "/.vibe/\n");
    write(project.path(), ".vibe/.gitignore", "*\n");
    assert!(run(project.path()).is_empty());
    fs::create_dir_all(project.path().join(".vibe/skills")).unwrap();
    assert!(run(project.path()).is_empty());
}

#[test]
fn check_project_runs_the_cell() {
    let project = old_project_with_a_skill();
    let report = check_project(project.path(), &CheckOptions::default());
    let ours = report
        .findings
        .iter()
        .filter(|finding| finding.check == CheckId::VibeDirectory)
        .count();
    assert_eq!(ours, 2, "got: {:?}", report.findings);
}

/// The cell is present in both registries under its wire name. Other
/// milestones add cells too, so this asserts presence, never a total.
#[test]
#[specmark::verifies(
    "spec://org.vibevm.core/vibevm/common/PROP-085#EXISTING-PROJECT-IGNORED-SKILLS-FINDING"
)]
fn the_cell_is_registered_under_its_wire_name() {
    assert_eq!(CheckId::VibeDirectory.as_str(), "vibe_directory");
    assert_eq!(VibeDirectoryCheck.id(), CheckId::VibeDirectory);
    assert!(CheckId::all().contains(&CheckId::VibeDirectory));
    assert!(
        all_checks()
            .iter()
            .any(|check| check.id() == CheckId::VibeDirectory)
    );
}
