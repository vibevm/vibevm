//! Section lookup in CHANGELOG.md.

pub(crate) fn section<'a>(changelog: &'a str, name: &str) -> Option<&'a str> {
    let heading = format!("## [{name}]");
    let mut pos = 0;
    let mut start = None;
    let mut end = changelog.len();
    for line in changelog.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if start.is_none() && trimmed.starts_with(&heading) {
            start = Some(pos + line.len());
        } else if start.is_some() && trimmed.starts_with("## [") {
            end = pos;
            break;
        }
        pos += line.len();
    }
    let text = changelog[start?..end].trim();
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = "# Changelog\n\n## [Unreleased]\n\n- Pending.\n\n## [1.0.0] — 2026-01-01\n\n**Upgrade notes.**\n\n- Renamed X. Break note: `formats/breaks/001.md`.\n\n## [0.9.0] — 2025-12-01\n\n- Older.\n";

    #[test]
    fn release_notes_section_stops_at_the_next_heading() {
        assert_eq!(
            section(FIXTURE, "1.0.0"),
            Some("**Upgrade notes.**\n\n- Renamed X. Break note: `formats/breaks/001.md`.")
        );
        assert_eq!(section(FIXTURE, "Unreleased"), Some("- Pending."));
        assert_eq!(section(FIXTURE, "1.0"), None);
        assert_eq!(section(FIXTURE, "9.9.9"), None);
        assert_eq!(section("## [1.0.0]\n\n## [0.9.0]", "1.0.0"), None);
    }

    #[test]
    fn release_notes_section_ignores_crlf() {
        assert_eq!(
            section(&FIXTURE.replace('\n', "\r\n"), "Unreleased"),
            Some("- Pending.")
        );
    }
}
