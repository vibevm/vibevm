specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;

#[test]
fn p3a2_step0_return_stack_and_header_polish_compile_red() {
    let mut stack = return_stack::NavReturnStack::default();
    let frame = return_stack::NavReturnFrame {
        screen: Screen::Worktrees,
        reason: return_stack::NavReturnReason::OpenInFiles,
        dual: None,
        filter: "pay".into(),
        columns_mode: true,
        common_dir: None,
        selected_path: None,
        selected_branch: Some("feat/billing".into()),
        files_left: None,
        files_right: None,
        files_focus: 0,
    };
    stack.push(frame.clone());
    assert_eq!(stack.pop(), Some(frame));
}

use crate::commands::tree::tui::ui::hit_map::HitTarget;
use ratatui_core::style::Modifier;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers as M};
use return_stack::{MAX_RETURN_DEPTH, NavReturnFrame, NavReturnReason};

fn app() -> WorkspaceApp {
    let mut app = WorkspaceApp::new(Screen::Worktrees, None, "/tmp/demo".into(), None, true);
    app.lang = UiLang::En;
    app.theme = Theme::default();
    app
}

#[test]
fn return_stack_preserves_dual_slots_marks_filter_dedups_and_caps_depth() {
    use slot_engine::{DualSlotState, SlotRootAnchor, history::SlotViewKind};
    let mut app = app();
    assert!(app.return_stack.is_empty());
    assert_eq!(app.pop_return_frame(), None);
    let mut dual =
        DualSlotState::for_worktrees("/repo/.git".into(), "repo".into(), "/place".into());
    dual.left.enter_node(SlotRootAnchor::PlaceNode {
        common_dir: "/repo/.git".into(),
        place_id: "billing".into(),
        place_label: "Billing".into(),
        branch: Some("feat/billing".into()),
        path: "/place".into(),
    });
    dual.left.cursor = Some("billing".into());
    dual.right.enter_node(SlotRootAnchor::Directory {
        path: "/place/src".into(),
    });
    dual.right.cursor = Some("invoice.rs".into());
    dual.right.view_mode = SlotViewKind::Columns;
    dual.marks.toggle("billing");
    dual.marks.toggle("invoice.rs");
    dual.link.relative_subdir = "src".into();
    dual.focus = 1;
    dual.tree_columns = 3;
    let frame = NavReturnFrame {
        screen: Screen::Worktrees,
        reason: NavReturnReason::OpenInFiles,
        dual: Some(dual),
        filter: "pay".into(),
        columns_mode: true,
        common_dir: Some("/repo/.git".into()),
        selected_path: Some("/place/src/invoice.rs".into()),
        selected_branch: Some("feat/billing".into()),
        files_left: Some("/place/src".into()),
        files_right: Some("/repo/src".into()),
        files_focus: 1,
    };
    app.push_return_frame(frame.clone());
    app.push_return_frame(frame.clone());
    assert_eq!(app.return_stack.len(), 1);
    assert_eq!(app.return_stack.peek(), Some(&frame));
    let mut second = frame.clone();
    second.reason = NavReturnReason::SearchJump;
    second.filter = "invoice".into();
    app.push_return_frame(second.clone());
    app.push_return_frame(frame.clone());
    assert_eq!(
        app.return_stack.len(),
        3,
        "only consecutive duplicates collapse"
    );
    assert_eq!(app.pop_return_frame(), Some(frame.clone()));
    assert_eq!(app.pop_return_frame(), Some(second));
    assert_eq!(app.pop_return_frame(), Some(frame.clone()));
    assert!(app.return_stack.is_empty());
    assert_eq!(MAX_RETURN_DEPTH, 64);
    for i in 0..MAX_RETURN_DEPTH + 3 {
        let mut next = frame.clone();
        next.filter = i.to_string();
        app.push_return_frame(next);
    }
    assert_eq!(app.return_stack.len(), MAX_RETURN_DEPTH);
    for i in (3..MAX_RETURN_DEPTH + 3).rev() {
        let mut expected = frame.clone();
        expected.filter = i.to_string();
        assert_eq!(app.pop_return_frame(), Some(expected));
    }
    assert_eq!(app.pop_return_frame(), None);
    app.push_return_frame(frame);
    app.return_stack.clear();
    assert!(app.return_stack.is_empty());
    assert_eq!(app.return_stack.peek(), None);
}

#[test]
fn designer_remark5_stubs_never_expose_internal_campaign_ids() {
    for screen in [
        Screen::Projects,
        Screen::Bookmarks,
        Screen::Commit,
        Screen::Log,
        Screen::Branches,
    ] {
        assert!(screen.is_stub());
        for lang in [UiLang::En, UiLang::Ru] {
            let description = screen.stub_description(lang).unwrap();
            for internal in ["vwt-", "2026", "Wave", "planned:"] {
                assert!(!description.contains(internal), "{description}");
            }
            assert!(description.contains(lang.tr("not available yet", "пока недоступно")));
        }
    }
}

fn row(buf: &Buffer, y: u16) -> String {
    (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect()
}

#[test]
fn designer_remark6_key_probe_is_single_language_and_highlights_received() {
    use keyboard_modal::KeyboardModal;
    let mut modal = KeyboardModal::key_probe();
    let KeyboardModal::KeyProbe(probe) = &mut modal else {
        unreachable!()
    };
    probe.record(KeyEvent::new(KeyCode::F(6), M::SHIFT), None);
    let theme = Theme::default();
    for lang in [UiLang::En, UiLang::Ru] {
        let area = Rect::new(0, 0, 120, 30);
        let mut buf = Buffer::empty(area);
        modal.draw(area, &mut buf, &theme, lang);
        let text = (0..area.height)
            .map(|y| row(&buf, y))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(text.contains(lang.tr(
            "Terminal Key Probe · Esc: close",
            "Проба клавиш терминала · Esc: закрыть",
        )));
        assert!(text.contains(lang.tr("received", "получено")));
        assert!(!text.contains(lang.tr("получено", "received")));
        for (needle, style) in [
            ("Shift+F6", theme.success().add_modifier(Modifier::BOLD)),
            ("Shift+F3", theme.text()),
            (lang.tr("Press each", "Нажмите"), theme.dim()),
            (lang.tr("Menu fallback", "Запасной способ"), theme.dim()),
        ] {
            let y = (0..area.height)
                .find(|y| row(&buf, *y).contains(needle))
                .unwrap();
            let line = row(&buf, y);
            let offset = line.find(needle).unwrap();
            let x = line[..offset].chars().count() as u16;
            assert_eq!(Some(buf[(x, y)].fg), style.fg);
            if needle == "Shift+F6" {
                assert!(buf[(x, y)].modifier.contains(Modifier::BOLD));
            }
        }
        let mut buf = Buffer::empty(area);
        KeyboardModal::assistant().draw(area, &mut buf, &theme, lang);
        let text = (0..area.height).map(|y| row(&buf, y)).collect::<String>();
        assert!(text.contains(lang.tr(
            "Keyboard Layout Assistant · Esc: close",
            "Помощник раскладки · Esc: закрыть",
        )));
    }
}

#[test]
fn designer_remarks7_and_8_narrow_active_tab_and_clear_top_right_pills() {
    let mut app = app();
    for width in [58, 120, 80] {
        let area = Rect::new(0, 0, width, 2);
        let mut buf = Buffer::empty(area);
        app.mouse.hits.clear();
        app.draw_chrome(area, &mut buf);
        let top = row(&buf, 0);
        assert!(!top.contains("FULL"));
        if width == 58 {
            let tabs = row(&buf, 1);
            assert!(tabs.contains("5 Worktrees") && tabs.contains('0'), "{tabs}");
            for digit in '0'..='9' {
                assert!((0..width).any(|x| app.mouse.hits.hit(x, 1)
                    == Some(HitTarget::Key(KeyCode::Char(digit), M::NONE))));
            }
        }
        if width >= 80 {
            assert!(top.contains("? Help") && top.contains("F1 Search"), "{top}");
        }
        assert_eq!(top.contains("F11 Full screen"), width >= 116);
        if width < 116 {
            assert!(!top.contains("F11"));
        }
        for code in [KeyCode::Char('?'), KeyCode::F(1), KeyCode::F(11)] {
            let found =
                (0..width).any(|x| app.mouse.hits.hit(x, 0) == Some(HitTarget::Key(code, M::NONE)));
            assert_eq!(found, code != KeyCode::F(11) || width >= 116);
        }
    }
}
