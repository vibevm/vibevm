use super::*;
use crate::commands::tree::tui::ui::MarkdownEditorConfig;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn rows(editor: &mut MarkdownEditor) -> Vec<String> {
    let area = Rect::new(0, 0, 100, 28);
    let mut buf = Buffer::empty(area);
    editor.render(area, &mut buf, &Theme::default());
    (0..area.height)
        .map(|y| (0..area.width).map(|x| buf[(x, y)].symbol()).collect())
        .collect()
}
fn press(ed: &mut MarkdownEditor, code: KeyCode, mods: KeyModifiers) {
    let _ = ed.handle_key(KeyEvent::new(code, mods));
}

#[test]
fn cached_picture_stays_below_its_source_box_and_in_reading_mode() {
    let root = tempfile::tempdir().unwrap();
    let picture = root.path().join("sample.png");
    // Two red pixels above two blue pixels: deterministic terminal half-blocks.
    std::fs::write(
        &picture,
        [
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 2,
            8, 2, 0, 0, 0, 253, 212, 154, 115, 0, 0, 0, 19, 73, 68, 65, 84, 120, 156, 99, 248, 207,
            192, 0, 68, 12, 12, 10, 255, 129, 8, 0, 28, 210, 4, 61, 95, 226, 121, 253, 0, 0, 0, 0,
            73, 69, 78, 68, 174, 66, 96, 130,
        ],
    )
    .unwrap();
    let cfg = MarkdownEditorConfig::document("Draft", UiLang::En).with_base_dir(root.path());
    let mut ed = MarkdownEditor::with_config("Introduction\n![cover](sample.png)", cfg);
    std::fs::remove_file(picture).unwrap(); // Frame rendering must not reopen it.
    let away = rows(&mut ed);
    assert!(away.iter().any(|r| r.contains('▀')));
    assert!(!away.iter().any(|r| r.contains("![cover]")));
    press(&mut ed, KeyCode::Down, KeyModifiers::NONE);
    let focused = rows(&mut ed);
    let source = focused
        .iter()
        .position(|r| r.contains("![cover](sample.png)"))
        .unwrap();
    let pixels = focused.iter().position(|r| r.contains('▀')).unwrap();
    assert!(source < pixels);
    press(&mut ed, KeyCode::F(3), KeyModifiers::NONE);
    press(&mut ed, KeyCode::F(3), KeyModifiers::NONE);
    let reading = rows(&mut ed);
    assert!(reading.iter().any(|r| r.contains('▀')));
    assert!(!reading.iter().any(|r| r.contains("![cover]")));
}
#[test]
fn rendered_utf16_and_localized_notice_share_the_converter() {
    let source = "![pic](./x.png)\n**😀**";
    for lang in [UiLang::En, UiLang::Ru] {
        let mut ed =
            MarkdownEditor::with_config(source, MarkdownEditorConfig::telegram("Caption", lang));
        let screen = rows(&mut ed).join("\n");
        let n = vibe_registry::spot::markdown::markdown_to_telegram(source)
            .text
            .encode_utf16()
            .count();
        assert!(screen.contains("[✓] Telegram") && screen.contains(&format!("UTF-16: {n} / 1024")));
        assert!(screen.contains(lang.tr("attach a cover", "приложите обложку")));
        press(&mut ed, KeyCode::Char('t'), KeyModifiers::CONTROL);
        let doc = rows(&mut ed).join("\n");
        assert!(doc.contains("[ ] Telegram") && !doc.contains("UTF-16:"));
    }
}
