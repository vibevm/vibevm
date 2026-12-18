#![deny(unsafe_code)]
use std::time::{Duration, Instant};

use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};

use super::source_editor::{SourceEditor, SourceEditorOutcome};
use super::source_editor_syntax::SOURCE_SYNTAX_ACTIONS;
use crate::commands::tree::tui::{
    settings::ui_prefs::EditorPrefs,
    theme::{PaletteName, Role, SyntaxToken, Theme, Tier},
};

fn buf_rows(buf: &Buffer, area: Rect) -> Vec<String> {
    (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect()
}

fn wait_syntax(ed: &mut SourceEditor) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        ed.poll_syntax();
        if !ed.has_pending_syntax() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

#[test]
fn workspace_polls_markdown_rust_fence_to_completion() -> anyhow::Result<()> {
    use super::{Screen, WorkspaceApp, files_bridge::Origin};

    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("demo.md");
    std::fs::write(&path, "```rust\nfn main() {}\n```\n")?;
    let mut app = WorkspaceApp::new(Screen::Files, None, tmp.path().to_owned(), None, true);
    assert!(app.install_editor(Origin::Files, path, None, true, false));
    assert!(app.has_pending_syntax(), "Rust fence should be pending");

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut changed = false;
    while app.has_pending_syntax() && Instant::now() < deadline {
        changed |= app.poll_syntax();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!app.has_pending_syntax(), "Rust fence did not converge");
    assert!(changed, "completed fence should request a redraw");
    Ok(())
}

#[test]
fn source_editor_highlights_rust_populates_colored_minimap_and_recolors_without_reparse() {
    let src = concat!(
        "fn main() {\n",
        "    let ok = true || false;\n",
        "    let ch = 'o';\n",
        "    let m = matches!(ok, true);\n",
        "    println!(\"{ch} {m}\");\n",
        "}\n",
    );
    let mut ed = SourceEditor::from_text(
        src,
        "demo.rs",
        super::UiLang::En,
        EditorPrefs::default(),
        false,
    );
    assert!(wait_syntax(&mut ed));
    assert_eq!(ed.syntax_status_label(false), "Rust");

    let area = Rect::new(0, 0, 120, 16);
    let dark = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let mut buf = Buffer::empty(area);
    ed.render(area, &mut buf, &dark);

    // Status line displays "Rust" instead of raw "rs".
    let rows = buf_rows(&buf, area);
    assert!(
        rows[14].contains("Rust"),
        "status bar missing Rust: {}",
        rows[14]
    );

    // Check the second character: the caret covers the first.
    let kw_fg = dark.syntax_style(SyntaxToken::Keyword).fg.unwrap();
    let fn_x = rows[1].find("fn ").expect("fn visible on row 1") as u16;
    assert_eq!(
        buf[(fn_x + 1, 1)].fg,
        kw_fg,
        "fn must render with Keyword color"
    );

    // Theme switch recolors without triggering a new tree-sitter parse.
    let parses_before = ed.syntax_parse_count();
    let light = Theme::new(PaletteName::MisanthropicLight, Tier::T3);
    let mut buf_light = Buffer::empty(area);
    ed.render(area, &mut buf_light, &light);
    assert_ne!(buf[(fn_x + 1, 1)].fg, buf_light[(fn_x + 1, 1)].fg);
    assert_eq!(ed.syntax_parse_count(), parses_before);
}

#[test]
fn source_editor_search_populates_minimap_markers_and_clears_on_esc() {
    let mut src = String::new();
    for i in 0..80 {
        if i == 5 || i == 60 {
            src.push_str(&format!("let needle_{i} = {i};\n"));
        } else {
            src.push_str(&format!("let other_{i} = {i};\n"));
        }
    }
    let mut ed = SourceEditor::from_text(
        &src,
        "hits.rs",
        super::UiLang::En,
        EditorPrefs::default(),
        false,
    );
    assert!(wait_syntax(&mut ed));

    let area = Rect::new(0, 0, 120, 24);
    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let mut buf = Buffer::empty(area);
    ed.render(area, &mut buf, &t3);

    // Ctrl+F + "needle" produces search markers on the right margin/minimap.
    let _ = ed.handle_key(KeyEvent::new(K::Char('f'), M::CONTROL));
    for ch in "needle".chars() {
        let _ = ed.handle_key(KeyEvent::new(K::Char(ch), M::NONE));
    }
    let mut buf_hits = Buffer::empty(area);
    ed.render(area, &mut buf_hits, &t3);
    let accent = t3.color(Role::Accent);
    let gold = t3.color(Role::Gold);
    let has_marker = (1..area.height.saturating_sub(3)).any(|y| {
        let fg = buf_hits[(area.width - 1, y)].fg;
        fg == accent || fg == gold
    });
    assert!(
        has_marker,
        "minimap right column must paint search hit markers"
    );

    // Esc clears search markers cleanly.
    assert_eq!(
        ed.handle_key(KeyEvent::new(K::Esc, M::NONE)),
        SourceEditorOutcome::Keep
    );
    let mut buf_after = Buffer::empty(area);
    ed.render(area, &mut buf_after, &t3);
    let still_accent =
        (1..area.height.saturating_sub(3)).any(|y| buf_after[(area.width - 1, y)].fg == accent);
    assert!(!still_accent, "Esc must clear search markers from minimap");
}

#[test]
fn source_editor_f9_language_override_and_large_file_status_and_action_metadata() {
    assert!(
        SOURCE_SYNTAX_ACTIONS
            .iter()
            .any(|a| a.id == "editor.syntax.language"
                && !a.name_en.is_empty()
                && !a.desc_en.is_empty()),
        "new #1c commands must declare id, name, and description for #1d vwt-keymap"
    );

    // Unknown extension starts Plain text, F9 -> Language switches to Rust for this session.
    let mut ed = SourceEditor::from_text(
        "fn custom() -> i32 { 1 }\n",
        "scratch.unknown",
        super::UiLang::En,
        EditorPrefs::default(),
        false,
    );
    assert_eq!(ed.syntax_status_label(false), "Plain text");
    ed.set_syntax_language_by_id(Some("builtin.rust"));
    assert!(wait_syntax(&mut ed));
    assert_eq!(ed.syntax_status_label(false), "Rust");

    // >10 MiB (plain_only) shows Plain · large file (Plain | large file on T0) and refuses override.
    let mut big = SourceEditor::from_text(
        "fn huge() {}\n",
        "huge.rs",
        super::UiLang::En,
        EditorPrefs::default(),
        true,
    );
    assert_eq!(big.syntax_status_label(false), "Plain · large file");
    assert_eq!(big.syntax_status_label(true), "Plain | large file");
    big.set_syntax_language_by_id(Some("builtin.rust"));
    assert_eq!(big.syntax_parse_count(), 0);
}
