use super::{check_sources, scan};
use std::path::Path;

pub(super) fn owned(path: &str, rule: &str) -> bool {
    if let Some(file) = path.strip_prefix("vibe-tui-kit/src/") {
        return file.starts_with("theme/")
            || matches!(
                file,
                "theme.rs"
                    | "glyphs.rs"
                    | "widgets/terminal_pane.rs"
                    | "widgets/window_frame.rs"
                    | "widgets/modal.rs"
                    | "widgets/ribbon.rs"
                    | "widgets/slim_bar.rs"
                    | "widgets/search_settings.rs"
            );
    }
    // vibemux renders its ribbon through vibe_tui_kit::widgets::RibbonView, not vibe-cli editor chrome.
    if path == "vibemux/src/shell/desktop/ribbon.rs" && rule == "RAW_EDITOR_CHROME" {
        return true;
    }
    // The compositor decodes, blends and clears terminal cells, not shell chrome.
    path.starts_with("vibemux/src/compositor/")
        && matches!(rule, "RAW_COLOR" | "RAW_DIM" | "RAW_CLEAR")
}

#[test]
fn no_raw_ui() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    check_sources(crates, &["vibe-tui-kit/src", "vibemux/src"], false);
}

#[test]
fn compositor_permissions_do_not_leak_to_screens_or_other_widgets() {
    let source = "fn draw() { Color::Red; Modifier::DIM; ratatui::widgets::Clear; Block::new(); }";
    for path in [
        "vibemux/src/shell/desktop/ribbon.rs",
        "vibe-tui-kit/src/widgets/other.rs",
    ] {
        let hits = scan(path, source);
        for rule in ["RAW_COLOR", "RAW_DIM", "RAW_CLEAR", "RAW_BLOCK"] {
            assert!(hits.contains_key(rule), "{path}: missing {rule}");
        }
    }
    let hits = scan("vibemux/src/compositor/mod.rs", source);
    assert_eq!(hits.keys().copied().collect::<Vec<_>>(), ["RAW_BLOCK"]);
}
