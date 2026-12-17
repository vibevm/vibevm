use super::super::*;
use crate::commands::tree::tui::theme::{PaletteName, Role, Theme, Tier};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::time::{Duration, Instant};

fn wait_fences(ed: &mut MarkdownEditor) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while ed.has_pending_syntax() {
        assert!(
            Instant::now() < deadline,
            "markdown fence syntax worker timed out"
        );
        ed.poll_syntax();
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn find_cell(
    buf: &Buffer,
    area: Rect,
    needle: &str,
) -> (ratatui_core::style::Color, ratatui_core::style::Color) {
    for y in area.y..area.bottom() {
        let row: String = (area.x..area.right())
            .map(|x| buf[(x, y)].symbol())
            .collect();
        if let Some(byte) = row.find(needle) {
            let col = row[..byte].chars().count() as u16;
            let cell = &buf[(area.x + col, y)];
            return (cell.fg, cell.bg);
        }
    }
    panic!("needle {needle:?} not found in buffer");
}

#[test]
fn known_language_markdown_fences_use_text_fg_on_code_bg_while_plain_fences_keep_code_fg() {
    let md = concat!(
        "# Title\n",
        "\n",
        "```rust\n",
        "if plain_ident >= 4 { }\n",
        "```\n",
        "\n",
        "```bash\n",
        "worker status_arg --queue\n",
        "```\n",
        "\n",
        "```\n",
        "unlabelled_body\n",
        "```\n",
    );
    let mut ed = MarkdownEditor::new(md, "Doc.md", UiLang::En);
    wait_fences(&mut ed);

    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let text_fg = theme.color(Role::Text);
    let code_fg = theme.code().fg.unwrap();
    let code_bg = theme
        .code()
        .bg
        .unwrap_or_else(|| theme.color(Role::Surface1));
    assert_ne!(
        text_fg, code_fg,
        "sanity: text fg and code fg must differ on MisanthropicDark"
    );

    let area = Rect::new(0, 0, 100, 24);
    // Live mode
    let mut buf = Buffer::empty(area);
    ed.render(area, &mut buf, &theme);

    let (rust_ident_fg, rust_ident_bg) = find_cell(&buf, area, "plain_ident");
    assert_eq!(
        rust_ident_fg, text_fg,
        "untokenized identifier in known-language rust fence must use text fg, not code fg"
    );
    assert_eq!(
        rust_ident_bg, code_bg,
        "known-language rust fence keeps code background"
    );

    let (bash_arg_fg, bash_arg_bg) = find_cell(&buf, area, "status_arg");
    assert_eq!(
        bash_arg_fg, text_fg,
        "untokenized argument in known-language bash fence must use text fg, not code fg"
    );
    assert_eq!(
        bash_arg_bg, code_bg,
        "known-language bash fence keeps code background"
    );

    let (plain_fg, plain_bg) = find_cell(&buf, area, "unlabelled_body");
    assert_eq!(
        plain_fg, code_fg,
        "unlabelled fence without language must stay on theme.code() fg"
    );
    assert_eq!(plain_bg, code_bg);

    let (frame_fg, frame_bg) = find_cell(&buf, area, "│");
    assert_eq!(
        frame_fg, code_fg,
        "fence frame border must stay on theme.code() fg"
    );
    assert_eq!(frame_bg, code_bg);

    // Source mode (Ctrl+E once from Live)
    ed.handle_key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::CONTROL));
    assert_eq!(ed.mode(), PreviewMode::Source);
    let mut src_buf = Buffer::empty(area);
    ed.render(area, &mut src_buf, &theme);
    let (src_rust_fg, src_rust_bg) = find_cell(&src_buf, area, "plain_ident");
    assert_eq!(
        src_rust_fg, text_fg,
        "Source mode known-language fence fallback must use text fg"
    );
    assert_eq!(src_rust_bg, code_bg);
    let (src_plain_fg, _) = find_cell(&src_buf, area, "unlabelled_body");
    assert_eq!(
        src_plain_fg, code_fg,
        "Source mode unlabelled fence must stay on theme.code() fg"
    );
}
