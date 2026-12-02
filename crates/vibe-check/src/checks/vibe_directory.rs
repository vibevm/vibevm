//! The `.vibe/` directory and another agent's skills (PROP-085 §4).
//!
//! `.vibe/skills/` belongs to another coding agent, and Spec Kit and OpenSpec
//! install that agent's skills there. A project created before `vibe init`
//! stopped ignoring it still hides those skills from git, and nothing else
//! would tell its owner. This cell reads the two ignore files and the
//! directory; it never runs git and never writes.

specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-085#EXISTING-PROJECT-IGNORED-SKILLS-FINDING"
);

use std::fs;
use std::path::{Path, PathBuf};

use specmark::{cell, spec};

use crate::{Check, CheckId, CheckOptions, CheckReport};

/// The [`CheckId::VibeDirectory`] cell.
#[cell(seam = "Check", variant = "vibe-directory")]
pub struct VibeDirectoryCheck;

impl Check for VibeDirectoryCheck {
    fn id(&self) -> CheckId {
        CheckId::VibeDirectory
    }

    /// PROP-085 §4 — two independent warnings, both only when `.vibe/skills/`
    /// is a directory with at least one entry: the root `.gitignore` still has
    /// the line `/.vibe/`, and `.vibe/.gitignore` has `*` without `!skills/`.
    #[spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-085#EXISTING-PROJECT-IGNORED-SKILLS-FINDING"
    )]
    #[spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-085#EXISTING-PROJECT-INNER-GITIGNORE-FINDING"
    )]
    fn run(&self, project_root: &Path, _opts: &CheckOptions, report: &mut CheckReport) {
        if !has_entries(&project_root.join(".vibe").join("skills")) {
            return;
        }
        if let Some(line) = first_line_equal(&project_root.join(".gitignore"), "/.vibe/") {
            report.warn(
                CheckId::VibeDirectory,
                Some(PathBuf::from(".gitignore")),
                Some(line),
                "`.vibe/skills/` holds another agent's skills but the root .gitignore ignores \
                 all of .vibe/; replace the line `/.vibe/` by `/.vibe/*` and `!/.vibe/skills/`",
            );
        }
        let inner = project_root.join(".vibe").join(".gitignore");
        if let Some(line) = first_line_equal(&inner, "*")
            && first_line_equal(&inner, "!skills/").is_none()
        {
            report.warn(
                CheckId::VibeDirectory,
                Some(PathBuf::from(".vibe/.gitignore")),
                Some(line),
                "`.vibe/.gitignore` ignores `skills/`, which holds another agent's skills; add \
                 the lines `!skills/` and `!skills/**`",
            );
        }
    }
}

/// Whether `directory` is a directory with at least one entry.
fn has_entries(directory: &Path) -> bool {
    fs::read_dir(directory).is_ok_and(|mut entries| entries.next().is_some())
}

/// The 1-based number of the first line of the file at `path` whose trimmed
/// text equals `text`; `None` when the file is absent, unreadable or has no
/// such line.
fn first_line_equal(path: &Path, text: &str) -> Option<usize> {
    let content = fs::read_to_string(path).ok()?;
    content
        .lines()
        .position(|line| line.trim() == text)
        .map(|index| index + 1)
}
