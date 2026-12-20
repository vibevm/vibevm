#![deny(unsafe_code)]
use super::super::{margins_modal::MarginsModal, sheet};
use super::*;
use crate::commands::tree::tui::{
    settings::page_prefs::IconSet,
    theme::{PaletteName, Tier},
};
use ratatui_core::{layout::Rect, style::Color};
fn spec() -> SheetSpec {
    SheetSpec {
        text_width: 78,
        pad_left: 4,
        pad_right: 4,
        pad_top: 1,
        pad_bottom: 1,
        ..Default::default()
    }
}
fn draft() -> DocLayoutDelta {
    DocLayoutDelta::from_spec(spec())
}
fn settings(path: &std::path::Path) -> TreeSettings {
    TreeSettings::with_paths(
        path.join("user.toml"),
        path.join("project.toml"),
        path.join("local.toml"),
    )
}
fn marker(kind: Kind, column: u16) -> RulerMarker {
    RulerMarker {
        kind,
        column,
        action: None,
    }
}
#[test]
fn full_thin_and_degraded_across_tiers() {
    let dir = tempfile::tempdir().unwrap();
    let prefs = settings(dir.path());
    for tier in [Tier::T3, Tier::T1, Tier::T0] {
        let theme = Theme::new(PaletteName::RosePine, tier);
        let mut g = ChromeGlyphs::for_config(tier, IconSet::Full, false);
        if g.mono {
            (
                g.manual_wrap,
                g.indent_level,
                g.handle_left,
                g.margin_left,
                g.margin_right,
            ) = ("!", "'", "[", ">", "<");
        }
        for (w, h, mode) in [
            (120, 36, RulerMode::Full),
            (80, 24, RulerMode::Full),
            (120, 36, RulerMode::Thin),
            (80, 24, RulerMode::Thin),
        ] {
            let full = mode == RulerMode::Full && h >= 26;
            let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
            let p = sheet::plan(Rect::new(0, 3, w, h - 3), spec());
            let y = if full { 2 } else { 3 };
            let mut state = RulerState::new(draft(), true);
            state.set_markers(vec![
                marker(Kind::ListBullet, 2),
                marker(Kind::ListText, 4),
                marker(Kind::TableColumn, 8),
                marker(Kind::ManualWrap, 12),
                marker(Kind::Indent, 14),
            ]);
            for focused in [false, true] {
                if focused {
                    state.key(KeyCode::F(6).into(), &prefs);
                    state.set_locked(false);
                }
                let hits = paint(&mut buf, p, mode, &state, g, &theme);
                let row: String = (0..w).map(|x| buf[(x, y)].symbol()).collect();
                assert!(
                    row.contains(if focused { g.unlocked } else { g.locked }),
                    "{row}"
                );
                if tier <= Tier::T1 {
                    assert!(buf.content.iter().all(|c| c.bg == Color::Reset));
                }
                if full || focused {
                    assert!(row.contains("10") && row.contains("20"));
                    assert_eq!(buf[(p.text.x, y)].symbol(), "0");
                    for (i, s) in [
                        (2, g.bullet),
                        (4, g.item_text),
                        (8, g.table_column),
                        (12, g.manual_wrap),
                        (14, g.indent_level),
                    ] {
                        assert_eq!(buf[(p.text.x + i, y)].symbol(), s);
                    }
                    assert!(hits.contains(&(p.text.x + 8, y, TableColumn(1))));
                } else {
                    assert!(
                        (p.text.x..p.text.right().saturating_sub(if g.mono { 3 } else { 0 }))
                            .all(|x| buf[(x, y)].symbol() == " "
                                || (g.mono && hits.contains(&(x, y, RightMargin))))
                    );
                    assert_eq!(buf[(p.text.x - 1, y)].symbol(), g.margin_left);
                    assert!(
                        g.mono
                            || hits.iter().any(|&(x, _, h)| h == RightMargin
                                && buf[(x, y)].symbol() == g.margin_right)
                    );
                }
                if full {
                    assert_eq!(
                        buf[(p.page.x, y)].symbol(),
                        if focused { g.handle_left } else { g.edge_left }
                    );
                }
            }
        }
    }
}
#[test]
fn drag_keyboard_and_live_status() {
    let dir = tempfile::tempdir().unwrap();
    let prefs = settings(dir.path());
    let mut r = RulerState::new(draft(), false);
    r.begin_drag(RightEdge, 103);
    r.drag_to(99, false);
    assert_eq!(
        r.status_hint(UiLang::Ru).unwrap(),
        "Правый край листа: +39 от центра · лист 78 · текст 70 · Ctrl: только эта сторона · Esc: отменить"
    );
    assert_eq!(
        r.status_hint(UiLang::En).unwrap(),
        "Right sheet edge: +39 from center · sheet 78 · text 70 · Ctrl: this side only · Esc: cancel"
    );
    assert_eq!(r.preview().sheet_left_offset, -39);
    r.drag_to(99, true);
    assert_eq!(r.preview().sheet_left_offset, -43);
    assert_eq!(r.preview().text_width, 74);
    r.key(KeyCode::Esc.into(), &prefs);
    assert_eq!(r.preview(), draft());
    r.key(KeyCode::F(6).into(), &prefs);
    r.key(KeyCode::Tab.into(), &prefs);
    r.key(KeyEvent::new(KeyCode::Left, KeyModifiers::SHIFT), &prefs);
    let d = r.preview();
    assert_eq!(
        (d.sheet_left_offset, d.sheet_right_offset, d.text_width),
        (-43, 42, 77)
    );
    assert_eq!(
        r.key(KeyCode::Enter.into(), &prefs),
        RulerAction::CommitDocLayout(d)
    );
    r.begin_drag(LeftMargin, 10);
    r.drag_to(12, false);
    assert_eq!(
        r.status_hint(UiLang::Ru).unwrap(),
        "Поле слева: 6 · лист 85 · текст 75 · Ctrl: только эта сторона · Esc: отменить"
    );
    r.cancel();
    assert_eq!(r.preview(), d);
}
#[test]
fn locked_geometry_but_not_text_and_restart() {
    let dir = tempfile::tempdir().unwrap();
    let prefs = settings(dir.path());
    let mut r = RulerState::new(draft(), read_page_prefs(&prefs.load()).size_lock);
    assert_eq!(
        locked_notice(UiLang::Ru),
        "Размеры листа закреплены — Ctrl+L или Макет → Замок (F9 Д Д)"
    );
    assert_eq!(
        locked_notice(UiLang::En),
        "Sheet sizes are locked — Ctrl+L or Layout → Lock (F9 L L)"
    );
    for h in [LeftEdge, RightEdge, LeftMargin, RightMargin] {
        assert_eq!(r.begin_drag(h, 10), RulerAction::LockedNotice);
    }
    r.key(KeyCode::F(6).into(), &prefs);
    for _ in 0..6 {
        assert_eq!(
            r.key(KeyCode::Right.into(), &prefs),
            RulerAction::LockedNotice
        );
        r.key(KeyCode::Tab.into(), &prefs);
    }
    assert_eq!(r.preview(), draft());
    r.set_markers(vec![
        marker(Kind::ListBullet, 0),
        marker(Kind::ListText, 2),
        marker(Kind::TableColumn, 4),
        marker(Kind::TableColumn, 12),
    ]);
    for h in [ListMarker, ListText] {
        r.begin_drag(h, 10);
        r.drag_to(11, false);
        assert!(r.status_hint(UiLang::Ru).unwrap().contains("Уровень 2"));
        assert_eq!(r.commit(), RulerAction::AdjustListIndent { level: 2 });
    }
    r.begin_drag(TableColumn(2), 12);
    r.drag_to(13, false);
    assert!(
        r.status_hint(UiLang::Ru)
            .unwrap()
            .starts_with("Столбец 2: ширина 9")
    );
    assert_eq!(
        r.commit(),
        RulerAction::AlignTableColumn {
            column: 2,
            width: 9
        }
    );
    assert_eq!(
        r.key(
            KeyEvent::new(KeyCode::Char('l'), KeyModifiers::CONTROL),
            &prefs
        ),
        RulerAction::SizeLock(false)
    );
    assert!(!read_page_prefs(&settings(dir.path()).load()).size_lock);
    r.begin_drag(LeftMargin, 10);
    r.drag_to(11, false);
    assert_eq!(r.preview().margins[0], 5);
    r.toggle_lock(&prefs);
    assert_eq!(r.preview(), draft());
    assert!(read_page_prefs(&settings(dir.path()).load()).size_lock);
}
#[test]
fn margins_modal_lock_bounds_and_reference() {
    assert!(matches!(
        MarginsModal::open(draft(), true),
        Err(RulerAction::LockedNotice)
    ));
    let mut m = MarginsModal::open(draft(), false).unwrap();
    assert_eq!(m.key(KeyCode::Right, true), RulerAction::LockedNotice);
    assert_eq!(m.key(KeyCode::Enter, true), RulerAction::LockedNotice);
    assert_eq!(m.preview(), draft());
    assert_eq!(
        draft().reference(78, UiLang::Ru),
        "78 · лист 86 (−43 … +43 от центра)"
    );
    let area = Rect::new(0, 0, 64, 24);
    let mut buf = Buffer::empty(area);
    let layout = m.paint(
        area,
        UiLang::Ru,
        &Theme::new(PaletteName::RosePine, Tier::T3),
        &mut buf,
    );
    let text: String = buf.content.iter().map(|c| c.symbol()).collect();
    assert!(text.contains("78 (60)"), "{text}");
    assert!(text.contains("Enter: применить") && text.contains("Esc: отмена"));
    let button = layout.buttons[0];
    let apply = &buf[(button.x, button.y)];
    assert!(apply.modifier.contains(ratatui_core::style::Modifier::BOLD));
    assert_eq!(apply.bg, buf[(layout.buttons[1].x, button.y)].bg);
    for key in [KeyCode::Left, KeyCode::Right] {
        for _ in 0..5 {
            for _ in 0..200 {
                m.key(key, false);
            }
            m.key(KeyCode::Tab, false);
        }
        if key == KeyCode::Left {
            assert_eq!(m.preview().margins, [0; 4]);
            assert_eq!(m.preview().text_width, 40);
        } else {
            assert_eq!(m.preview().margins, [16, 16, 4, 4]);
            assert_eq!(m.preview().text_width, 160);
        }
    }
    assert_eq!(
        m.key(KeyCode::Enter, false),
        RulerAction::CommitDocLayout(m.preview())
    );
}

#[test]
fn marker_suppresses_both_decade_digits() {
    let theme = Theme::new(PaletteName::RosePine, Tier::T3);
    let g = ChromeGlyphs::for_config(Tier::T3, IconSet::Full, false);
    let p = sheet::plan(Rect::new(0, 3, 120, 33), spec());
    let mut buf = Buffer::empty(Rect::new(0, 0, 120, 36));
    let mut state = RulerState::new(draft(), true);
    for col in [10, 11] {
        state.set_markers(vec![marker(Kind::TableColumn, col)]);
        paint(&mut buf, p, RulerMode::Full, &state, g, &theme);
        assert_eq!(buf[(p.text.x + col, 2)].symbol(), g.table_column);
        assert_eq!(buf[(p.text.x + 21 - col, 2)].symbol(), " ");
    }
}

#[test]
fn split_canvas_and_ruler_ink() {
    for tier in [Tier::T3, Tier::T2] {
        let theme = Theme::new(PaletteName::MisanthropicDark, tier);
        let g = ChromeGlyphs::for_config(tier, IconSet::Full, false);
        let mut buf = Buffer::empty(Rect::new(0, 0, 201, 36));
        let left = sheet::plan(Rect::new(0, 3, 100, 33), spec());
        let right = sheet::plan(Rect::new(101, 3, 100, 33), spec());
        let state = RulerState::new(draft(), true);
        let hits = paint_split(&mut buf, left, right, RulerMode::Full, &state, g, &theme);
        for x in 0..201 {
            if ![left, right]
                .iter()
                .any(|p| (p.page.x..p.page.right()).contains(&x))
            {
                assert_eq!(Some(buf[(x, 2)].bg), theme.canvas().bg);
            }
        }
        for p in [left, right] {
            assert!(hits.contains(&(p.page.x, 2, LeftEdge)));
            assert_eq!(buf[(right.page.right(), 2)].symbol(), g.locked);
            assert_eq!(
                (0..201)
                    .filter(|&x| buf[(x, 2)].symbol() == g.locked)
                    .count(),
                1
            );
            assert_eq!(
                Some(buf[(p.text.x, 2)].fg),
                theme.chrome_muted_on(theme.page()).fg
            );
            for x in [
                p.page.x,
                p.text.x - 1,
                p.text.x + 1,
                p.text.x + 5,
                p.text.right(),
            ] {
                assert_eq!(Some(buf[(x, 2)].fg), theme.page_mark().fg);
            }
        }
    }
}
#[test]
fn distinct_ascii_and_simple_rulers() {
    for (tier, icons) in [(Tier::T0, IconSet::Full), (Tier::T3, IconSet::Simple)] {
        let theme = Theme::new(PaletteName::RosePine, tier);
        let g = ChromeGlyphs::for_config(tier, icons, false);
        let mut buf = Buffer::empty(Rect::new(0, 0, 120, 36));
        let p = sheet::plan(Rect::new(0, 3, 120, 33), spec());
        let mut state = RulerState::new(draft(), false);
        state.set_markers(vec![marker(Kind::ManualWrap, 2), marker(Kind::Indent, 3)]);
        paint(&mut buf, p, RulerMode::Full, &state, g, &theme);
        let row: String = (0..120).map(|x| buf[(x, 2)].symbol()).collect();
        if g.mono {
            assert!(row.is_ascii());
            assert!(
                row.contains("[-->0.!\x27.:") && row.contains("<--]"),
                "{row}"
            );
        } else {
            assert!(row.contains("├──│0·::·┬") && row.contains("│──┤"), "{row}");
        }
    }
}
#[test]
fn narrow_lock_stays_on_page_and_thin_bars_are_paired() {
    for tier in [Tier::T0, Tier::T3] {
        let theme = Theme::new(PaletteName::RosePine, tier);
        let g = ChromeGlyphs::for_config(tier, IconSet::Full, false);
        for gutter in [0, 4] {
            let mut buf = Buffer::empty(Rect::new(0, 0, 64, 24));
            let p = sheet::plan(
                Rect::new(0, 3, 64, 21),
                SheetSpec {
                    gutter,
                    fit_to_window: true,
                    pad_right: 2,
                    ..spec()
                },
            );
            for locked in [true, false] {
                paint(
                    &mut buf,
                    p,
                    RulerMode::Thin,
                    &RulerState::new(draft(), locked),
                    g,
                    &theme,
                );
                let last = &buf[(63, 3)];
                let row: String = (0..64).map(|x| buf[(x, 3)].symbol()).collect();
                assert!(
                    row.ends_with(if locked { g.locked } else { g.unlocked }),
                    "{row}"
                );
                if !g.mono {
                    assert_eq!(Some(last.bg), theme.page().bg);
                } else {
                    assert!(!row.contains("<="));
                }
            }
        }
    }
}

#[test]
fn mono_lock_has_a_clear_gap() {
    for w in [64, 80] {
        let mut buf = Buffer::empty(Rect::new(0, 0, w, 24));
        let p = sheet::plan(Rect::new(0, 3, w, 21), spec());
        let theme = Theme::new(PaletteName::Midnight, Tier::T0);
        let g = ChromeGlyphs::for_config(Tier::T0, IconSet::Full, false);
        paint(
            &mut buf,
            p,
            RulerMode::Thin,
            &RulerState::new(draft(), true),
            g,
            &theme,
        );
        let row: String = (0..w).map(|x| buf[(x, 3)].symbol()).collect();
        assert!(row.contains(" [=]"), "{row}");
    }
}

#[test]
fn code_ruler_excludes_minimap_from_paper_and_drag_hits() {
    let theme = Theme::new(PaletteName::Midnight, Tier::T3);
    let g = ChromeGlyphs::for_config(Tier::T3, IconSet::Full, false);
    for (w, h) in [(120, 36), (80, 24)] {
        let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
        let p = sheet::plan(
            Rect::new(0, 3, w, h - 3),
            SheetSpec {
                code: true,
                right_slot: 10,
                pad_right: 2,
                ..spec()
            },
        );
        let edge = p.right_slot.x - 1;
        let y = if h == 36 { 2 } else { 3 };
        for locked in [true, false] {
            let mut state = RulerState::new(draft(), locked);
            state.focus = Some(RightEdge);
            let hits = paint(&mut buf, p, RulerMode::Full, &state, g, &theme);
            assert!(hits.contains(&(edge, y, RightEdge)));
            assert_eq!(
                buf[(edge, y)].symbol(),
                if locked { g.edge_right } else { g.handle_right }
            );
            for x in edge + 1..w {
                assert_eq!(Some(buf[(x, y)].bg), theme.canvas().bg);
            }
        }
    }
}

#[test]
fn right_edge_drag_only_accents_right_and_names_edge() {
    let t = Theme::new(PaletteName::Midnight, Tier::T3);
    let g = ChromeGlyphs::for_config(Tier::T3, IconSet::Full, false);
    let mut b = Buffer::empty(Rect::new(0, 0, 120, 36));
    let p = sheet::plan(Rect::new(0, 3, 120, 33), spec());
    let mut state = RulerState::new(draft(), false);
    state.focus = Some(LeftEdge);
    let hint = state.frame_hint(UiLang::Ru, p).unwrap();
    assert!(
        hint.starts_with("Левый край листа")
            && hint.contains("←/→: сдвиг · Tab: далее · Esc: выйти · замок открыт: Ctrl+L · лист")
    );
    state.begin_drag(RightEdge, p.page.right() - 1);
    paint(&mut b, p, RulerMode::Full, &state, g, &t);
    let right = &b[(p.page.right() - 1, 2)];
    assert_eq!(right.symbol(), "▌");
    assert_eq!(Some(right.bg), t.ribbon_focused_style().bg);
    assert_ne!(b[(p.page.x, 2)].bg, right.bg);
    assert!(
        state
            .frame_hint(UiLang::En, p)
            .unwrap()
            .starts_with("Right sheet edge: +43 from center")
    );
}
#[test]
fn split_lock_follows_paper_and_code_lock_precedes_scrollbar() {
    for (w, h) in [(120, 36), (80, 24), (64, 24)] {
        let mut b = Buffer::empty(Rect::new(0, 0, w, h));
        let area = Rect::new(0, 3, w, h - 3);
        let [l, r] = sheet::split(area, w == 120, spec(), spec());
        for tier in [Tier::T0, Tier::T3] {
            let theme = Theme::new(PaletteName::Midnight, tier);
            let g = ChromeGlyphs::for_config(tier, IconSet::Full, false);
            let state = RulerState::new(draft(), true);
            paint_split(&mut b, l, r, RulerMode::Full, &state, g, &theme);
            let y = if h == 36 { 2 } else { 3 };
            let line: String = (0..w).map(|x| b[(x, y)].symbol()).collect();
            if g.mono {
                assert!(line.contains(" [=]"), "{line}");
            } else {
                assert_eq!(Some(b[(r.paper().right(), y)].bg), theme.page().bg);
                if h == 36 {
                    assert!(line.contains("┤◆"), "{line}");
                }
            }
            if w == 80 && !g.mono {
                let p = sheet::plan(
                    area,
                    SheetSpec {
                        code: true,
                        gutter: 4,
                        right_slot: 1,
                        ..spec()
                    },
                );
                paint(&mut b, p, RulerMode::Thin, &state, g, &theme);
                assert_eq!(b[(78, 3)].symbol(), "◆");
                assert_eq!(b[(79, 3)].symbol(), " ");
            }
        }
    }
}

#[test]
fn ambiguous_wide_ruler_and_glyphs_are_single_cell() {
    use unicode_width::UnicodeWidthStr;
    let t = Theme::new(PaletteName::Midnight, Tier::T3);
    let g = ChromeGlyphs::for_config(Tier::T3, IconSet::Full, true);
    let mut b = Buffer::empty(Rect::new(0, 0, 120, 36));
    let p = sheet::plan(Rect::new(0, 3, 120, 33), spec());
    let mut state = RulerState::new(draft(), true);
    state.set_markers(vec![
        marker(Kind::ListBullet, 2),
        marker(Kind::ListText, 4),
        marker(Kind::TableColumn, 8),
        marker(Kind::Indent, 14),
    ]);
    paint(&mut b, p, RulerMode::Full, &state, g, &t);
    for cell in &b.content {
        assert!(cell.symbol().width_cjk() <= 1, "{}", cell.symbol());
    }
    for symbol in [
        g.space,
        g.nbsp,
        g.paragraph,
        g.line_end,
        g.soft_hyphen,
        g.zero_width,
        g.bidi,
        g.continuation,
        g.checked,
        g.unchecked,
        g.find,
        g.indent,
        g.outdent,
        g.locked,
        g.unlocked,
        g.tick,
        g.slider,
        g.thumb,
        g.scrollbar(),
    ] {
        assert!(symbol.is_ascii(), "{symbol}");
    }
}

#[test]
fn narrow_focus_keeps_actions_before_dimensions() {
    let p = sheet::plan(Rect::new(0, 3, 80, 21), spec());
    let mut state = RulerState::new(draft(), true);
    state.focus = Some(ListMarker);
    assert_eq!(
        state.frame_hint(UiLang::Ru, p).unwrap(),
        "▼ отступ пункта · ←/→: сдвиг · Tab: далее · Esc: выйти · замок закрыт: Ctrl+L"
    );
    assert_eq!(
        state.frame_hint(UiLang::En, p).unwrap(),
        "▼ list indent · ←/→: move · Tab: next · Esc: exit · lock on: Ctrl+L"
    );
}
