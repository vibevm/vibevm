//! Fresh break notes must reach the release notes: [Unreleased] cites each one.

use anyhow::{Result, bail};

/// A new break note must reach the user's release notes, so the Unreleased section must cite its path.
pub(super) fn check_break_note_citations(notes: &[String], changelog: &str) -> Result<()> {
    let unreleased = crate::dist::changelog::section(changelog, "Unreleased").unwrap_or("");
    let uncited: Vec<_> = notes.iter().filter(|note| !unreleased.contains(note.as_str())).map(|note| format!("wire-diff: {note} is new but CHANGELOG.md [Unreleased] does not cite it; add an upgrade note ending 'Break note: `{note}`.'")).collect();
    if uncited.is_empty() {
        return Ok(());
    }
    bail!("{}", uncited.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTE: &str = "formats/breaks/014.md";

    #[test]
    fn break_note_citation_uncited_fresh_note_is_red() {
        let error = check_break_note_citations(&[NOTE.into()], "## [Unreleased]\n\n- Changed X.\n")
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            "wire-diff: formats/breaks/014.md is new but CHANGELOG.md [Unreleased] does not cite it; add an upgrade note ending 'Break note: `formats/breaks/014.md`.'"
        );
    }

    #[test]
    fn break_note_citation_in_unreleased_is_green() {
        assert!(
            check_break_note_citations(
                &[NOTE.into()],
                "## [Unreleased]\r\n\r\n- Changed X. Break note: `formats/breaks/014.md`.\r\n"
            )
            .is_ok()
        );
    }

    #[test]
    fn break_note_citation_in_a_dated_section_does_not_count() {
        let changelog = "## [Unreleased]\n\n- Changed X.\n\n## [1.0.11] — 2026-11-03\n\n- Break note: `formats/breaks/014.md`.\n";
        assert!(check_break_note_citations(&[NOTE.into()], changelog).is_err());
    }

    #[test]
    fn break_note_citation_without_fresh_notes_is_green() {
        assert!(check_break_note_citations(&[], "").is_ok());
    }
}
