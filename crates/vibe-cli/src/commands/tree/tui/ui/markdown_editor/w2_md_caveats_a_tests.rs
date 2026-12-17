use super::super::*;
use crate::commands::tree::tui::theme::{PaletteName, Theme, Tier};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn editor(text: &str) -> MarkdownEditor {
    MarkdownEditor::new(text, "Draft", UiLang::En)
}

fn key(ed: &mut MarkdownEditor, code: KeyCode) {
    ed.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
}

#[test]
fn prose_wraps_at_word_boundaries_instead_of_splitting_words_mid_letter() {
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let mut ed = editor("alpha beta gamma delta epsilon");
    let area = Rect::new(0, 0, 22, 10);
    let mut buf = Buffer::empty(area);
    ed.render(area, &mut buf, &theme);

    let mut rendered_lines = Vec::new();
    for y in 0..area.height {
        let s: String = (0..area.width).map(|x| buf[(x, y)].symbol()).collect();
        let t = s.trim();
        if t.contains("alpha")
            || t.contains("beta")
            || t.contains("gamma")
            || t.contains("delta")
            || t.contains("epsilon")
        {
            rendered_lines.push(t.to_owned());
        }
    }
    assert!(
        rendered_lines.len() >= 2,
        "prose must wrap onto multiple rows at width 24: {rendered_lines:?}"
    );
    let joined = rendered_lines.join(" ");
    for word in ["alpha", "beta", "gamma", "delta", "epsilon"] {
        assert!(
            rendered_lines.iter().any(|l| l.contains(word)),
            "word {word:?} must stay intact on a single visual row, not split across rows: {rendered_lines:?} (joined={joined:?})"
        );
    }
}

#[test]
fn up_and_down_follow_live_projected_visual_rows_when_syntax_is_hidden() {
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    // 50 raw chars, but only 34 visual cols in Live mode when cursor is at col 0
    // (the four unfocused **word** spans hide 16 delimiter characters).
    let line0 = "**alpha** **beta** **gamma** **delta** **epsilon**";
    let line1 = "second line";
    let mut ed = editor(&format!("{line0}\n{line1}"));
    // Render into a 44-col frame so inner body width is ~40 (fits 34 visual cols, < 50 raw chars).
    let area = Rect::new(0, 0, 44, 12);
    let mut buf = Buffer::empty(area);
    ed.render(area, &mut buf, &theme);

    assert_eq!((ed.cursor_row, ed.cursor_col), (0, 0));
    key(&mut ed, KeyCode::Down);
    assert_eq!(
        ed.cursor_row, 1,
        "Down from a line whose Live visual width fits on 1 row must move to line 1, not a phantom raw-text wrap row"
    );
    key(&mut ed, KeyCode::Up);
    assert_eq!(ed.cursor_row, 0);

    // And inside a truly wrapped multi-word prose paragraph, Down moves 1 visual row within line 0.
    let para = "one two three four five six seven eight nine ten eleven twelve";
    let mut ed2 = editor(&format!("{para}\nafter"));
    ed2.render(
        Rect::new(0, 0, 32, 12),
        &mut Buffer::empty(Rect::new(0, 0, 32, 12)),
        &theme,
    );
    key(&mut ed2, KeyCode::Home);
    key(&mut ed2, KeyCode::Down);
    assert_eq!(
        ed2.cursor_row, 0,
        "Down from first visual row of wrapped paragraph must move to second visual row of same line"
    );
    assert!(ed2.cursor_col > 0 && ed2.cursor_col < para.len());
}

#[test]
fn page_down_and_page_up_step_by_visual_rows_inside_a_tall_paragraph() {
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    // Single logical paragraph that wraps across > 12 visual rows at narrow width.
    let para = "word ".repeat(80);
    let mut ed = editor(&format!("{para}\ntail line"));
    let area = Rect::new(0, 0, 26, 8);
    let mut buf = Buffer::empty(area);
    ed.render(area, &mut buf, &theme);

    assert_eq!((ed.cursor_row, ed.cursor_col), (0, 0));
    key(&mut ed, KeyCode::PageDown);
    assert_eq!(
        ed.cursor_row, 0,
        "PageDown inside a multi-page single paragraph must advance by visual rows within line 0, not jump straight to line 1"
    );
    let after_pgdn = ed.cursor_col;
    assert!(
        after_pgdn > 0,
        "PageDown must advance cursor_col inside the tall paragraph"
    );

    key(&mut ed, KeyCode::PageUp);
    assert_eq!(ed.cursor_row, 0);
    assert!(
        ed.cursor_col < after_pgdn,
        "PageUp must step back by visual rows inside the tall paragraph"
    );
}
