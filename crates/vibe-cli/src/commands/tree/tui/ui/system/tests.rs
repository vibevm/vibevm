#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::theme::PaletteName;
use activity::*;
use cursor::*;
use form::*;
use hint_bar::*;
use modal::*;
use panel::*;
use screen_frame::*;
use table::*;
use wrap::*;

fn matrix(mut check: impl FnMut(Rect, &Theme, &'static str)) {
    for (w, h) in [(120, 36), (80, 24), (64, 24)] {
        for tier in [Tier::T3, Tier::T2, Tier::T1, Tier::T0] {
            for text in ["Branches", "Ветки"] {
                check(
                    Rect::new(1, 2, w, h),
                    &Theme::new(PaletteName::MisanthropicDark, tier).with_unicode_frames(true),
                    text,
                );
            }
        }
    }
}
fn line(b: &Buffer, y: u16) -> String {
    (b.area.x..b.area.right())
        .map(|x| b[(x, y)].symbol())
        .collect()
}
fn ascii(b: &Buffer, s: &SystemStyle<'_>) {
    if s.mono() {
        assert!(
            b.area
                .positions()
                .all(|p| !b[p].symbol().contains(|c| "╭╮╰╯│─·…⚠✓✕→▸●◇▾".contains(c)))
        );
    }
}
fn hints(label: &str) -> Vec<HintEntry<'_>> {
    vec![
        HintEntry {
            key: "Ctrl+Shift+F",
            label,
            priority: 3,
            is_help: false,
        },
        HintEntry {
            key: "b",
            label,
            priority: 1,
            is_help: false,
        },
        HintEntry {
            key: "?",
            label,
            priority: 9,
            is_help: true,
        },
    ]
}
fn fields(label: &str) -> Vec<FormField<'_>> {
    let f = FormField {
        label,
        value: "",
        placeholder: "main",
        caption: Some("example"),
        focused: true,
        enabled: true,
    };
    vec![
        f,
        FormField {
            label: "X",
            value: "v2",
            caption: None,
            ..f
        },
    ]
}
#[test]
fn frame_keeps_context_when_operation_starts() {
    matrix(|a, t, text| {
        let mut b = Buffer::empty(a);
        let s = SystemStyle(t);
        let f = ScreenFrame::plan(a);
        assert_eq!(f.body.y, a.y + 2);
        assert_eq!(f.hints.y, a.bottom() - 1);
        assert!(f.air_row.is_some());
        assert!(
            ScreenFrame::plan(Rect { height: 15, ..a })
                .air_row
                .is_none()
        );
        paint_context_bar(f.context, text, "main", None, t, &mut b);
        let before = line(&b, a.y);
        BackgroundActivity {
            verb: "Fetch",
            target: "origin",
            detail: &"detail ".repeat(30),
            kind: StatusKind::Success,
        }
        .paint(f.context, text, "main", t, &mut b);
        let after = line(&b, a.y);
        assert!(after.starts_with(before.trim_end()));
        assert!(after.contains(if s.mono() {
            "+ Fetch origin"
        } else {
            "✓ Fetch origin"
        }));
        assert_eq!(f, ScreenFrame::plan(a));
        ascii(&b, &s);
    });
}
#[test]
fn panel_air_and_cursor() {
    for (width, pad) in [(22, 2), (20, 2), (19, 1), (10, 1), (9, 0)] {
        let inner = Panel::layout(Rect::new(2, 2, width, 6), 0).inner;
        assert_eq!((inner.x, inner.width), (2 + pad, width - 2 * pad));
    }
    matrix(|a, t, text| {
        let s = SystemStyle(t);
        let mut b = Buffer::empty(a);
        let panels = PanelGroup::split_horizontal(a, &[(15, 1), (15, 2)], 1);
        assert_eq!(panels[0].right() + 1, panels[1].x);
        assert_eq!(panels[1].right(), a.right());
        let tight = PanelGroup::split_horizontal(Rect { width: 30, ..a }, &[(15, 1), (15, 2)], 1);
        assert_eq!(tight[0].right(), tight[1].x);
        let inner = Panel::paint(panels[0], text, true, t, &mut b);
        Panel::paint(panels[1], text, false, t, &mut b);
        assert!(line(&b, a.y).contains(&format!(" {} ", display(text, s.tier()))));
        let row = Rect { height: 1, ..inner };
        paint_row_bg(row, CursorState::Active, t, &mut b);
        assert_eq!(line(&b, row.y).contains('>'), s.mono());
        for p in row.positions() {
            assert!(b[p].modifier.contains(Modifier::BOLD));
            if s.mono() {
                assert!(b[p].modifier.contains(Modifier::REVERSED));
            } else {
                assert_eq!(Some(b[p].bg), s.active().bg);
            }
        }
        paint_row_bg(row, CursorState::Inactive, t, &mut b);
        assert!(!line(&b, row.y).contains('>'));
        assert!(row.positions().all(|p| Some(b[p].bg) == s.inactive().bg));
        ascii(&b, &s);
    });
}
#[test]
fn submit_hint_tracks_form_availability_without_hiding_navigation() {
    for (create, field, cancel) in [("create", "field", "cancel"), ("создать", "поле", "отмена")]
    {
        for enabled in [false, true] {
            let mut entries = [("Enter", create), ("Tab", field), ("Esc", cancel)]
                .into_iter()
                .map(|(key, label)| HintEntry {
                    key,
                    label,
                    priority: 0,
                    is_help: false,
                })
                .collect();
            HintBar::gate_submit(&mut entries, "Enter", enabled);
            let mut buf = Buffer::empty(Rect::new(0, 0, 80, 1));
            HintBar::paint(buf.area, &entries, true, &Theme::default(), &mut buf);
            let bar = line(&buf, 0);
            assert_eq!(bar.contains(&format!("Enter: {create}")), enabled);
            assert!(bar.contains(&format!("Tab: {field}")));
            assert!(bar.contains(&format!("Esc: {cancel}")));
        }
    }
}

#[test]
fn hints_are_atomic_and_help_survives() {
    matrix(|a, t, text| {
        let mut b = Buffer::empty(a);
        let s = SystemStyle(t);
        let entries = hints(text);
        for width in 1..=a.width {
            let spans = HintBar::paint(Rect { width, ..a }, &entries, true, t, &mut b);
            let last = spans.last().unwrap();
            assert_eq!(last.original_index, 2);
            assert!(last.x + last.width <= a.x + width);
            if width == 1 {
                assert_eq!(last.text, "?");
            }
            for h in &spans {
                let e = entries[h.original_index];
                let shown: String = (h.x..h.x + h.width).map(|x| b[(x, a.y)].symbol()).collect();
                assert!(
                    shown == "?"
                        || shown
                            == format!(
                                "{}: {}",
                                e.key,
                                display(
                                    if text == "Ветки" {
                                        "ветки"
                                    } else {
                                        text
                                    },
                                    s.tier()
                                )
                            )
                );
            }
            assert!(!line(&b, a.y).trim_end().ends_with(['|', '·']));
        }
        ascii(&b, &s);
    });
}
#[test]
fn table_drops_by_rank_and_keeps_paths_dates_separate() {
    let col = |id, min, weight, drop_rank| TableCol {
        id,
        title: String::from(id),
        min,
        weight,
        align: TableAlign::Left,
        truncate: TruncateMode::Tail,
        drop_rank,
    };
    let mut cols = [
        col("path", 8, 1, None),
        col("name", 8, 0, None),
        col("date", 5, 0, Some(2)),
        col("author", 7, 0, Some(1)),
    ];
    cols[0].truncate = TruncateMode::Head;
    cols[2].align = TableAlign::Right;
    assert_eq!(TableGeometry::plan(24, &cols).columns.len(), 2);
    matrix(|a, t, text| {
        let s = SystemStyle(t);
        let mut b = Buffer::empty(a);
        let row = Rect {
            width: 25,
            height: 1,
            ..a
        };
        let g = TableGeometry::plan(25, &cols);
        assert_eq!(g.columns.last().unwrap().index, 2);
        paint_table_header(row, &g, &cols, t, &mut b);
        assert!(line(&b, row.y).contains("path"));
        paint_table_row(
            row,
            &g,
            &cols,
            &["root/path/end", &format!("{text}12345678"), "12"],
            t,
            &mut b,
        );
        let rendered = line(&b, row.y);
        assert!(rendered.starts_with(if s.mono() {
            "...h/end  "
        } else {
            "…ath/end  "
        }));
        assert!(
            rendered
                .trim_end()
                .ends_with(if s.mono() { "...     12" } else { "…     12" })
        );
        assert!(!rendered.contains('|'));
        ascii(&b, &s);
    });
}
#[test]
fn centered_loading_and_empty() {
    matrix(|a, t, text| {
        let s = SystemStyle(t);
        let mut b = Buffer::empty(a);
        let msg = display(text, s.tier());
        let x = a.x + (a.width - cells(msg.width())) / 2;
        paint_loading(a, text, t, &mut b);
        let y = a.y + (a.height - 1) / 2;
        assert_eq!(
            b[(x, y)].symbol(),
            &msg[..msg.chars().next().unwrap().len_utf8()]
        );
        empty::EmptyState::paint(a, text, Some("Add"), t, &mut b);
        assert_eq!(line(&b, y + 1).trim(), "Add");
        ascii(&b, &s);
    });
}
#[test]
fn cyrillic_wrap_and_graphemes() {
    assert_eq!(wrap_text("  один два три", 9), ["  один", "  два три"]);
    assert_eq!(wrap_indented("! ", 2, "один два", 6), ["! один", "  два"]);
    assert_eq!(wrap_text("ёй", 1), ["ё", "й"]);
    assert!(wrap_text("ё", 0).is_empty());
    assert_eq!(truncate_tail("е\u{301}жик", 2, Tier::T1), "е\u{301}…");
    assert_eq!(truncate_head("ab界", 3, Tier::T3), "…界");
}
#[test]
fn only_one_field_highlights_and_caption_aligns() {
    matrix(|a, t, text| {
        let s = SystemStyle(t);
        let mut b = Buffer::empty(a);
        Form::paint(a, &fields(text), t, &mut b);
        let x = a.x + cells(display(text, s.tier()).width()) + 2;
        assert_eq!(b[(x, a.y)].symbol(), "[");
        assert_eq!(b[(x, a.y + 2)].symbol(), "[");
        assert_eq!(b[(x + 2, a.y + 1)].symbol(), "e");
        assert!(b[(x, a.y)].modifier.contains(Modifier::BOLD));
        assert!(!b[(x, a.y + 2)].modifier.contains(Modifier::BOLD));
        ascii(&b, &s);
    });
}
#[test]
fn modal_kinds_title_hits_scroll_and_footer() {
    use ModalKind::*;
    matrix(|a, t, text| {
        let s = SystemStyle(t);
        for kind in [Confirm, Danger, Form, List, Menu, Message] {
            let mut b = Buffer::empty(a);
            let msg = format!("{text}\n").repeat(60);
            let blocks = match kind {
                Confirm => vec![ModalBlock::Heading(text), ModalBlock::Paragraph(text)],
                Danger => vec![
                    ModalBlock::KeyValue(vec![(text, "main")]),
                    ModalBlock::RadioRow {
                        options: vec![("Soft", false), ("Mixed", true)],
                        caption: Some(text),
                    },
                    ModalBlock::Warning(text),
                    ModalBlock::Note(text),
                ],
                Form => vec![ModalBlock::Fields(fields(text))],
                List => vec![ModalBlock::ListRows(
                    (0..60)
                        .map(|i| ListRow {
                            label: text,
                            active: i == 59,
                        })
                        .collect(),
                )],
                Menu => vec![ModalBlock::MenuItems(vec![MenuItem {
                    group: Some(text),
                    label: text,
                    key: "F2",
                    danger: true,
                    active: false,
                }])],
                Message => vec![ModalBlock::Paragraph(&msg)],
            };
            let spec = ModalSpec {
                kind,
                title: text,
                blocks,
                buttons: vec![
                    ModalButton {
                        label: "Cancel",
                        enabled: true,
                        destructive: false,
                    },
                    ModalButton {
                        label: text,
                        enabled: true,
                        destructive: true,
                    },
                ],
                focused_button: 0,
                max_width: 70,
                max_height: 20,
                hint_entries: hints(text),
            };
            let measured = Modal::measure(a, &spec, t);
            let l =
                Modal::paint_scrolled(a, &spec, if kind == Message { 30 } else { 0 }, t, &mut b);
            assert_eq!(measured.outer, l.outer);
            assert!(l.outer.width < a.width && l.outer.height < a.height);
            let title = &b[(l.outer.x + 2, l.outer.y)];
            assert!(title.modifier.contains(Modifier::BOLD));
            if kind == Danger {
                assert_eq!(title.symbol(), if s.mono() { "!" } else { "⚠" });
            } else {
                assert!(!title.modifier.contains(Modifier::REVERSED));
                assert_eq!(Some(title.fg), s.text().fg);
            }
            let [cancel, action] = l.buttons[..] else {
                panic!()
            };
            assert_eq!(
                b[(cancel.x, cancel.y)].symbol(),
                if s.mono() { ">" } else { "[" }
            );
            assert_eq!(cancel.right() + 4, action.x);
            assert!(cancel.x > l.outer.x);
            assert!((cancel.x - l.outer.x).abs_diff(l.outer.right() - action.right()) <= 1);
            assert!(line(&b, a.bottom() - 1).contains("?:"));
            if kind == List {
                assert_eq!(l.items.last().unwrap().0, 59);
                assert!(l.offset > 0);
            }
            if kind == Menu {
                assert_eq!(l.items.len(), 1);
                assert_eq!(b[(l.body.right() - 1, l.items[0].1.y)].symbol(), "2");
            }
            if kind == Message {
                assert_eq!(l.offset, 30);
            }
            if kind == Confirm {
                assert_eq!(l.body.y, l.outer.y + 2);
                assert_eq!(cancel.y, l.body.bottom() + 1);
            }
            ascii(&b, &s);
        }
    });
}

#[test]
fn mono_preserves_localized_text() {
    let text = "Коммиты Ветки Детали Отмена Сбросить ветку";
    assert_eq!(display(text, Tier::T0), text);
    assert_eq!(
        display("╭─╮│╰─╯…·⚠✓✕→▸●◇▾", Tier::T0),
        "+-+|+-+...|!+x->>*ov"
    );
}
