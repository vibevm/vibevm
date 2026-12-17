use super::*;
use crate::commands::tree::tui::theme::{PaletteName, Theme, Tier};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn editor(text: &str) -> MarkdownEditor {
    MarkdownEditor::new(text, "Draft", UiLang::En)
}

fn key(ed: &mut MarkdownEditor, code: KeyCode) {
    ed.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
}

fn ctrl(ed: &mut MarkdownEditor, c: char) {
    ed.handle_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL));
}

#[test]
fn list_continuation_supports_plus_expandable_quote_and_resets_checked_box() {
    let mut ed = editor("  + alpha");
    key(&mut ed, KeyCode::End);
    key(&mut ed, KeyCode::Enter);
    assert_eq!(ed.value(), "  + alpha\n  + ");

    let mut ed2 = editor("  **> hidden");
    key(&mut ed2, KeyCode::End);
    key(&mut ed2, KeyCode::Enter);
    assert_eq!(ed2.value(), "  **> hidden\n  **> ");

    let mut ed3 = editor("  - [x] done");
    key(&mut ed3, KeyCode::End);
    key(&mut ed3, KeyCode::Enter);
    assert_eq!(ed3.value(), "  - [x] done\n  - [ ] ");

    let mut ed4 = editor("- [X] DONE");
    key(&mut ed4, KeyCode::End);
    key(&mut ed4, KeyCode::Enter);
    assert_eq!(ed4.value(), "- [X] DONE\n- [ ] ");
}

#[test]
fn heading_and_quote_cycles_preserve_leading_indentation_and_recognize_star_expandable() {
    let mut ed = editor("  # Title");
    key(&mut ed, KeyCode::End);
    ed.cycle_heading();
    assert_eq!(ed.value(), "  ## Title");
    ed.cycle_heading();
    assert_eq!(ed.value(), "  ### Title");
    ed.cycle_heading();
    assert_eq!(ed.value(), "  Title");

    let mut q = editor("  **> secret");
    key(&mut q, KeyCode::End);
    q.cycle_quote();
    assert_eq!(q.value(), "  secret");
    q.cycle_quote();
    assert_eq!(q.value(), "  > secret");
    q.cycle_quote();
    assert_eq!(q.value(), "  >! secret");
}

#[test]
fn table_widths_reset_across_horizontal_rule_and_image_separator() {
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let area = Rect::new(0, 0, 80, 18);

    let solo_src = "| a | b |\n| - | - |\n| 1 | 2 |\n";
    let mut solo = editor(solo_src);
    ctrl(&mut solo, 'e');
    ctrl(&mut solo, 'e');
    assert_eq!(solo.preview_mode(), PreviewMode::Reading);
    let mut solo_buf = Buffer::empty(area);
    solo.render(area, &mut solo_buf, &theme);

    let sep_src = concat!(
        "| very_wide_column_header_one | second |\n",
        "| --- | --- |\n",
        "| long_content_value_here | x |\n",
        "---\n",
        "| a | b |\n",
        "| - | - |\n",
        "| 1 | 2 |\n",
    );
    let mut sep = editor(sep_src);
    ctrl(&mut sep, 'e');
    ctrl(&mut sep, 'e');
    assert_eq!(sep.preview_mode(), PreviewMode::Reading);
    let mut sep_buf = Buffer::empty(area);
    sep.render(area, &mut sep_buf, &theme);

    let row_text = |buf: &Buffer, needle: &str| -> String {
        for y in 0..area.height {
            let line: String = (0..area.width).map(|x| buf[(x, y)].symbol()).collect();
            if line.contains(needle) {
                return line;
            }
        }
        panic!("row containing {needle:?} not found");
    };
    assert_eq!(
        row_text(&sep_buf, " a "),
        row_text(&solo_buf, " a "),
        "second table after horizontal rule must not inherit wide column widths from first table"
    );
}
