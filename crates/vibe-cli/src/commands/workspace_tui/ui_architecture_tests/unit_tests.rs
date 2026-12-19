#![deny(unsafe_code)]

use super::*;

#[test]
fn rejects_raw_ui_outside_owned_paths() {
    let path = "src/commands/workspace_tui/log/render.rs";
    for (body, rule, n) in [
        (
            "use ratatui_widgets::clear::Clear as C; C.render(area, buf);",
            "RAW_CLEAR",
            2,
        ),
        ("ratatui::style::Color::Rgb(1,2,3);", "RAW_COLOR", 1),
        ("Block::bordered();", "RAW_BLOCK", 1),
        ("theme.accent(); Role::Accent;", "RAW_ACCENT", 2),
        ("Modifier::DIM;", "RAW_DIM", 1),
        ("McKeyBar::paint();", "MC_KEYBAR", 1),
        (
            "use ui::{Window as W, KeyCap as K}; W::centered_with();",
            "RAW_WINDOW",
            1,
        ),
        ("KeyBar { items: &[KeyCap { key }] };", "RAW_KEYBAR", 2),
        (
            "use ratatui::style::{Color as C}; vec![f(C::Red), C::Indexed(3)];",
            "RAW_COLOR",
            2,
        ),
    ] {
        let counts = scan(path, &format!("fn draw() {{ {body} }}"));
        assert_eq!(counts, Counts::from([(rule, n)]), "{body}");
        let error = check_ui(path, &counts).unwrap_err();
        assert!(error.contains(path) && error.contains(rule), "{error}");
    }
}

#[test]
fn ignores_domain_names_literals_and_tests() {
    let source = r#"
        fn draw() {
            PendingAction::Clear; vec.clear(); // Block::bordered()
            println!("Block::bordered Modifier::DIM");
        }
        #[cfg(test)] mod tests { use ratatui::widgets::Clear; fn draw() { theme.accent(); } }
        #[cfg(test)] fn helper() { Block::default(); }
    "#;
    assert!(scan("screen.rs", source).is_empty());
}

#[test]
fn rejects_mc_bar_outside_parity_screens() {
    let source = "use ui::McKeyBar as Bar; fn draw(){Bar::paint();}";
    assert!(scan("src/commands/workspace_tui/log/render.rs", source).contains_key("MC_KEYBAR"));
    assert!(scan("src/commands/workspace_tui/worktrees/render.rs", source).is_empty());
}

#[test]
fn raw_diff_has_only_one_owner() {
    assert!(owned("src/commands/tree/tui/ui/diff/render.rs", "RAW_DIFF"));
    for path in [
        "src/commands/workspace_tui/log/worker.rs",
        "src/commands/workspace_tui/commit/shelf_view.rs",
        "src/commands/workspace_tui/file_manager/viewer_diff.rs",
        "src/commands/workspace_tui/changes/render.rs",
    ] {
        assert!(!owned(path, "RAW_DIFF"), "{path}");
    }
    let badge =
        r#"fn draw(){ match k { Ok => ("+",theme.success()), Err => ("!",theme.danger()) } }"#;
    assert!(scan("screen.rs", badge).is_empty());
    let unrelated = r#"fn sign(){text("+");} fn status(){theme.success();}"#;
    assert!(scan("screen.rs", unrelated).is_empty());
}

#[test]
fn no_raw_sheet_frame() {
    for path in [
        "editor_chrome/synthetic.rs",
        "markdown_editor/page.rs",
        "markdown_editor/body_page.rs",
        "editor/widget_page.rs",
        "source_editor_page.rs",
    ] {
        let path = format!("src/commands/tree/tui/ui/{path}");
        for body in [
            r#"let _ = "╔";"#,
            "let _ = '┘';",
            r#"format!("┌──┐");"#,
            "use ui::Block as B; B::bordered();",
            "draw_frame();",
            "sheet.draw_frame();",
        ] {
            let counts = scan(&path, &format!("fn draw() {{ {body} }}"));
            assert!(counts.contains_key("RAW_SHEET_FRAME"), "{path}: {body}");
        }
    }
    for path in ["markdown_editor/split.rs", "markdown_editor/body_frames.rs"] {
        assert!(!scan(path, "fn draw() { draw_frame(); }").contains_key("RAW_SHEET_FRAME"));
    }
}

#[test]
fn rejects_rogue_editor_chrome_and_preset_rendering() {
    for body in [
        "theme.ribbon_band();",
        "theme.ribbon_body();",
        "RibbonView::draw();",
        "draw_status_bar();",
        "ruler::paint();",
        "draw_keybar();",
        "use ui::ruler as r; r::paint();",
        "use ui::draw_status_bar as draw; draw();",
    ] {
        let source = format!("fn draw(){{{body}}}");
        assert!(
            scan("src/commands/workspace_tui/rogue.rs", &source).contains_key("RAW_EDITOR_CHROME"),
            "{body}"
        );
        assert!(scan(&format!("{}shell.rs", editor_chrome::OWNER), &source).is_empty());
    }
    assert!(
        scan(
            &format!("{}shell.rs", editor_chrome::OWNER),
            "fn draw(){if preset==AppearancePreset::Word{}} "
        )
        .contains_key("PRESET_RENDER")
    );
}
