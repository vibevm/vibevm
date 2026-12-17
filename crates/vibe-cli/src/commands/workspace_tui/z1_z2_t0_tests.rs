use super::Help;
use crate::commands::tree::tui::{
    theme::{PaletteName, Role, Theme, Tier},
    ui::{DangerModal, DangerModalState, MarkdownEditor, hit_map::HitMap},
};
use crate::commands::workspace_tui::{Screen, UiLang, keyboard_modal::KeyboardModal};
use ratatui_core::{buffer::Buffer, layout::Rect};

fn buf_text(buf: &Buffer, area: Rect) -> String {
    (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn help_uses_modal_air_padding_and_collapses_narrow() {
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let help = Help {
        open: true,
        ..Help::default()
    };
    let area = Rect::new(0, 0, 120, 36);
    let mut buf = Buffer::empty(area);
    let mut hits = HitMap::default();
    help.draw(area, &mut buf, &theme, UiLang::En, Screen::Log, &mut hits);

    let mut top_left = None;
    for y in 0..area.height {
        for x in 0..area.width {
            if buf[(x, y)].symbol() == "╭" {
                top_left = Some((x, y));
                break;
            }
        }
        if top_left.is_some() {
            break;
        }
    }
    let (bx, by) = top_left.expect("Help modal must draw a bordered Window");
    assert_eq!(
        buf[(bx + 1, by + 1)].symbol(),
        " ",
        "expected vertical ModalAir padding below top border"
    );
    assert_eq!(
        buf[(bx + 1, by + 2)].symbol(),
        " ",
        "expected left ModalAir horizontal padding col 1"
    );
    assert_eq!(
        buf[(bx + 2, by + 2)].symbol(),
        " ",
        "expected left ModalAir horizontal padding col 2"
    );
    assert_eq!(
        buf[(bx + 3, by + 2)].symbol(),
        "◆",
        "expected Help heading right after 2-col ModalAir padding"
    );

    let narrow = Rect::new(0, 0, 40, 12);
    let mut narrow_buf = Buffer::empty(narrow);
    let mut narrow_hits = HitMap::default();
    help.draw(
        narrow,
        &mut narrow_buf,
        &theme,
        UiLang::En,
        Screen::Log,
        &mut narrow_hits,
    );
    assert!(buf_text(&narrow_buf, narrow).contains("Workspace"));
}

#[test]
fn keyboard_modal_drops_caret_marker_on_t3_and_keeps_on_t0() {
    let modal = KeyboardModal::assistant();
    let area = Rect::new(0, 0, 100, 24);
    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let t0 = Theme::new(PaletteName::MisanthropicDark, Tier::T0);

    let mut buf3 = Buffer::empty(area);
    modal.draw(area, &mut buf3, &t3, UiLang::En);
    let text3 = buf_text(&buf3, area);
    assert!(
        !text3.contains("> "),
        "T3 KeyboardModal must not draw '>' focus marker:\n{text3}"
    );
    let accent = t3.color(Role::Accent);
    assert!(
        buf3.content.iter().any(|c| c.bg == accent),
        "T3 KeyboardModal must highlight selected row with active selection"
    );

    let mut buf0 = Buffer::empty(area);
    modal.draw(area, &mut buf0, &t0, UiLang::En);
    let text0 = buf_text(&buf0, area);
    assert!(
        text0.contains("> "),
        "T0 KeyboardModal must retain '>' focus marker:\n{text0}"
    );
}

#[test]
fn danger_modal_uses_warning_on_t3_and_ascii_bang_on_t0() {
    let modal = DangerModal::new(
        "Delete worktree?",
        vec!["Branch main will be removed".into()],
        "Esc cancel",
        UiLang::En,
    );
    let state = DangerModalState::new();
    let area = Rect::new(0, 0, 100, 24);
    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let t0 = Theme::new(PaletteName::MisanthropicDark, Tier::T0);

    let mut buf3 = Buffer::empty(area);
    modal.render(area, &mut buf3, &t3, &state);
    assert!(buf_text(&buf3, area).contains("⚠ DANGER ZONE"));

    let mut buf0 = Buffer::empty(area);
    modal.render(area, &mut buf0, &t0, &state);
    let text0 = buf_text(&buf0, area);
    assert!(text0.contains("! DANGER ZONE"));
    assert!(
        buf0.content.iter().all(|c| c.symbol().is_ascii()),
        "T0 DangerModal emitted non-ASCII:\n{text0}"
    );
}

#[test]
fn markdown_editor_t0_is_strictly_native_ascii() {
    let sample = concat!(
        "# Heading\n\n",
        "**bold** ||hidden spoiler|| [docs](https://v) - [x] task\n\n",
        "```rust\nlet x = 1;\n```\n\n",
        "![very long image alt description that clips cleanly](./missing-image-file.png)\n",
    );
    let mut editor = MarkdownEditor::new(sample, "notes.md", UiLang::En);
    let t0 = Theme::new(PaletteName::MisanthropicDark, Tier::T0);
    let area = Rect::new(0, 0, 120, 36);
    let mut buf = Buffer::empty(area);
    editor.render(area, &mut buf, &t0);

    let non_ascii: Vec<&str> = buf
        .content
        .iter()
        .map(|c| c.symbol())
        .filter(|s| !s.is_ascii())
        .collect();
    assert!(
        non_ascii.is_empty(),
        "MarkdownEditor T0 must emit strictly ASCII cells, found: {non_ascii:?}"
    );
}
