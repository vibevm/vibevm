#![deny(unsafe_code)]
//! File sessions use the shared sheet, not a second box around the page.
//! Markdown split.rs and body_frames.rs are reserved for embedded non-file
//! sessions and T0–T1 code boxes; neither is a file-session page renderer.

pub(super) fn sheet_renderer(path: &str) -> bool {
    path.contains("/editor_chrome/")
        || [
            "/markdown_editor/page.rs",
            "/markdown_editor/body_page.rs",
            "/editor/widget_page.rs",
            "/source_editor_page.rs",
        ]
        .iter()
        .any(|suffix| path.ends_with(suffix))
}

pub(super) fn corner(c: char) -> bool {
    matches!(c, '╔' | '╗' | '╚' | '╝' | '┌' | '┐' | '└' | '┘')
}
