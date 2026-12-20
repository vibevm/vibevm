#![deny(unsafe_code)]
use super::super::{
    contribution::{KeybarSlot, WrapPolicy},
    keybar::draw_keybar,
    stats_modal::*,
};
use super::*;
use crate::commands::tree::tui::{settings::page_prefs::IconSet, theme::PaletteName};

struct Editor(bool);
impl EditorShellContribution for Editor {
    fn wrap_policy(&self) -> WrapPolicy {
        if self.0 {
            WrapPolicy::Prose
        } else {
            WrapPolicy::Code {
                continuation_indent: 4,
            }
        }
    }
    fn status_segments(&self) -> Vec<StatusSegment> {
        if self.0 {
            vec![StatusSegment {
                label: "Чтение Живой Исходник Рядом".into(),
                compact: Some("Живой".into()),
                id: "modes",
                drop_rank: rank::MODES,
                action: None,
            }]
        } else {
            vec![
                StatusSegment {
                    label: "Rust".into(),
                    compact: None,
                    id: status_id::LANGUAGE,
                    drop_rank: rank::NEVER,
                    action: Some("language"),
                },
                StatusSegment {
                    label: "пробелы: 4".into(),
                    compact: None,
                    id: "indent",
                    drop_rank: rank::ENCODING,
                    action: None,
                },
            ]
        }
    }
    fn keybar_slots(&self) -> Vec<KeybarSlot> {
        if !self.0 {
            return vec![];
        }
        vec![
            KeybarSlot {
                number: 3,
                label: "Режим".into(),
                action: "mode",
            },
            KeybarSlot {
                number: 4,
                label: "Рядом".into(),
                action: "split",
            },
        ]
    }
}
fn theme(tier: Tier) -> Theme {
    Theme::new(PaletteName::MisanthropicDark, tier)
}
fn state() -> StatusBar<'static> {
    StatusBar {
        read_only: false,
        file_name: None,
        dirty: false,
        ribbon_hidden: false,
        mode: StatusBarMode::Word,
        lang: UiLang::Ru,
        glyphs: ChromeGlyphs::for_config(Tier::T3, IconSet::Full, false),
        line: 3,
        column: 12,
        heading: Some((1, 4)),
        words: 98,
        selected_words: None,
        telegram: None,
        encoding: "UTF-8",
        eol: "LF",
        show_all: false,
        no_wrap: false,
        unlocked: true,
        width: 78,
        effective_width: 78,
        chrome_hint: None,
        transient_notice: None,
        char_under_caret: None,
    }
}
fn text(buf: &Buffer) -> String {
    buf.content.iter().map(|c| c.symbol()).collect()
}
fn render(w: u16, s: &StatusBar<'_>, markdown: bool) -> (String, StatusHitPlan) {
    let area = Rect::new(4, 7, w, 1);
    let mut buf = Buffer::empty(area);
    let plan = draw_status_bar(
        area,
        s,
        &Editor(markdown),
        &theme(if s.glyphs.mono { Tier::T0 } else { Tier::T3 }),
        &mut buf,
    );
    (text(&buf), plan)
}
#[test]
fn exact_degradation_order() {
    let mut previous = 0;
    for width in (52..=160).rev() {
        let row = render(width, &state(), true).0;
        let flags = ["━●━━━", "UTF-8", "Чтение", "Заголовок", "Строка"].map(|s| row.contains(s));
        let step = flags.iter().take_while(|&&v| !v).count();
        assert!(flags[step..].iter().all(|&v| v), "{width}: {row}");
        assert!(step == previous || step == previous + 1, "{width}: {row}");
        previous = step;
        assert!(
            row.contains(if step == 0 { "▸ 78" } else { "◂ 78 ▸" }),
            "{width}: {row}"
        );
        assert!(
            row.contains(if step >= 3 {
                "Живой ▾"
            } else {
                "Живой  Исходник"
            }),
            "{width}: {row}"
        );
        assert!(row.contains("Слов: 98"));
    }
    assert_eq!(previous, 5);
}
#[test]
fn quiet_flags_and_source() {
    let mut s = state();
    s.mode = StatusBarMode::Quiet;
    s.unlocked = false;
    s.selected_words = Some(45);
    let (row, plan) = render(80, &s, false);
    assert_eq!(row.trim(), "3:12 · Rust");
    assert_eq!(plan.hit_test(11, 7), Some(Target::CustomAction("language")));
    s.unlocked = true;
    s.no_wrap = true;
    s.show_all = true;
    let row = render(80, &s, true).0;
    assert!(row.contains("¶ все · без переноса · замок открыт"));
    assert!(row.ends_with("Живой"));
}
#[test]
fn telegram_and_clamped_width() {
    let mut s = state();
    s.telegram = Some((870, 1024, 2));
    s.effective_width = 52;
    let row = render(180, &s, true).0;
    assert!(row.contains("UTF-16: 870 / 1024"));
    assert!(row.ends_with("◂ 78 (52) ▸"));
    let row = render(64, &s, true).0;
    for label in ["3:12", "98", "870/1024", "!2", "флажки 1"] {
        assert!(row.contains(label), "{row}");
    }
}
#[test]
fn overrides_hide_hits() {
    let mut s = state();
    s.char_under_caret = Some('\u{a0}');
    s.glyphs = ChromeGlyphs::for_config(Tier::T0, IconSet::Full, false);
    for (hint, notice, expected) in [
        (None, None, "U+00A0 неразрывный пробел"),
        (Some("Жирный · Ctrl+B"), None, "Жирный · Ctrl+B"),
        (Some("Ширина"), Some("Сохранено"), "Ширина"),
    ] {
        s.chrome_hint = hint;
        s.transient_notice = notice;
        let (row, plan) = render(80, &s, true);
        assert_eq!(row.trim(), expected);
        assert!(plan.hits.is_empty());
    }
}
#[test]
fn hit_rects_match_cells_and_lock() {
    let mut s = state();
    let (row, plan) = render(160, &s, true);
    for (needle, target) in [
        ("Строка 3, столбец 12", Target::GotoLine),
        ("Слов: 98", Target::Stats),
        ("Живой", Target::SelectMode(1)),
        ("◂", Target::WidthMinus),
        ("━●━━━", Target::WidthSlider),
        ("▸", Target::WidthPlus),
    ] {
        let x = 4 + row[..row.find(needle).unwrap()].width() as u16;
        for col in x..x + needle.width() as u16 {
            assert_eq!(plan.hit_test(col, 7), Some(target));
        }
        assert_eq!(plan.hit_test(x, 8), None);
        assert_eq!(plan.hit_test(x - 1, 7), None);
    }
    s.unlocked = false;
    let (_, plan) = render(64, &s, true);
    assert!(plan.hits.iter().any(|(_, t)| *t == Target::CycleMode));
    assert_eq!(plan.hit_test(67, 7), Some(Target::WidthSlider));
}
#[test]
fn stats_unicode_and_paragraphs() {
    assert_eq!(DocumentStats::compute("", None), DocumentStats::default());
    let s = DocumentStats::compute("Привет мир\r\nHello\r\n\r\nWorld", Some("мир Hello"));
    assert_eq!(
        s,
        DocumentStats {
            words: 4,
            selected_words: Some(2),
            chars_with_spaces: 20,
            chars_without_spaces: 19,
            paragraphs: 2,
            lines: 4,
            reading_minutes: 1
        }
    );
    assert_eq!(
        DocumentStats::compute(&"word ".repeat(201), None).reading_minutes,
        2
    );
}
#[test]
fn m1_dialogs() {
    for tier in [Tier::T3, Tier::T0] {
        for (w, h) in [(120, 36), (80, 24)] {
            let area = Rect::new(0, 0, w, h);
            let t = theme(tier);
            let mut buf = Buffer::empty(area);
            let stats = StatsModal(DocumentStats::compute("Привет мир", Some("мир")));
            let layout = stats.draw(area, UiLang::Ru, &t, &mut buf);
            assert_eq!(layout.buttons.len(), 1);
            let button = layout.buttons[0];
            assert!(
                (button.x..button.right()).all(|x| buf[(x, button.y - 1)].symbol() == " "),
                "{}",
                text(&buf)
            );
            let screen = text(&buf);
            for label in [
                "Статистика",
                "Слов: 2",
                "Знаков с пробелами: 10",
                "Знаков без пробелов: 9",
                "Абзацев: 1",
                "Строк: 1",
                "Слова в выделении",
                "Время чтения",
                "1 мин",
                "Готово",
            ] {
                assert!(screen.contains(label), "{screen}");
            }
            let mut buf = Buffer::empty(area);
            let info = FileInfoModal {
                path: "/docs/test.md",
                encoding: "UTF-8",
                eol: "CRLF",
                byte_size: 1234,
                words: 2,
                lines: 1,
            };
            let layout = info.draw(area, UiLang::Ru, &t, &mut buf);
            assert_eq!(layout.buttons.len(), 1);
            let screen = text(&buf);
            for label in [
                "Сведения",
                "/docs/test.md",
                "UTF-8",
                "CRLF",
                "1234",
                "Готово",
            ] {
                assert!(screen.contains(label), "{screen}");
            }
        }
    }
}
#[test]
fn shared_keybar() {
    for md in [true, false] {
        for lang in [UiLang::Ru, UiLang::En] {
            let area = Rect::new(2, 23, 120, 1);
            let mut buf = Buffer::empty(area);
            let hits = draw_keybar(area, lang, &Editor(md), &theme(Tier::T3), &mut buf);
            let row = text(&buf);
            assert_eq!(hits[0].1, 1);
            assert!(row.starts_with(lang.tr("F1: Search", "F1: Поиск")));
            assert_eq!(row.matches(lang.tr("Close", "Закрыть")).count(), 1);
            assert!(row.ends_with(lang.tr("F10: Close", "F10: Закрыть")));
            assert!(!row.contains("Esc"));
            assert!(row.contains(lang.tr("F9: Ribbon", "F9: Лента")));
            assert_eq!(row.contains("F3: Режим"), md);
            assert_eq!(row.contains("F4: Рядом"), md);
            assert_eq!(
                hits.iter()
                    .find(|(r, _)| r.contains((121, 23).into()))
                    .unwrap()
                    .1,
                10
            );
        }
    }
}

#[test]
fn expanded_mode_is_distinct_at_every_tier() {
    for tier in [Tier::T3, Tier::T2, Tier::T1, Tier::T0] {
        let mut s = state();
        s.glyphs = ChromeGlyphs::for_config(tier, IconSet::Full, false);
        let area = Rect::new(0, 0, 180, 1);
        let mut buf = Buffer::empty(area);
        let plan = draw_status_bar(area, &s, &Editor(true), &theme(tier), &mut buf);
        let cell = |i| {
            &buf[(
                plan.hits
                    .iter()
                    .find(|(_, t)| *t == Target::SelectMode(i))
                    .unwrap()
                    .0
                    .x,
                0,
            )]
        };
        if tier != Tier::T0 {
            assert_ne!(cell(1).style(), cell(0).style(), "{tier:?}");
        } else {
            assert!(!cell(1).modifier.contains(Modifier::REVERSED));
        }
        if tier == Tier::T0 {
            assert!(text(&buf).contains("[Живой]"));
        }
        if tier == Tier::T1 {
            assert!(
                cell(1)
                    .modifier
                    .contains(Modifier::BOLD | Modifier::UNDERLINED)
            );
        }
    }
}

#[test]
fn status_prefix_survives_notices_and_truncation() {
    let mut s = state();
    s.ribbon_hidden = true;
    s.file_name = Some("guide.md".into());
    assert!(render(80, &s, true).0.starts_with("guide.md · "));
    s.dirty = true;
    s.read_only = true;
    assert!(
        render(80, &s, true)
            .0
            .starts_with("guide.md ● · только чтение · ")
    );
    s.file_name = Some("界".repeat(80));
    s.chrome_hint = Some("hint");
    for w in 16..80 {
        let row = render(w, &s, true).0;
        assert!(row.contains("●") && row.contains("только чтение"), "{row}");
    }
    s.glyphs = ChromeGlyphs::for_config(Tier::T0, IconSet::Full, false);
    s.file_name = Some("guide.md".into());
    s.chrome_hint = None;
    s.show_all = true;
    let row = render(180, &s, true).0;
    assert!(row.starts_with("guide.md * | только чтение") && row.contains("$ знаки"));
    s.lang = UiLang::En;
    let row = render(180, &s, true).0;
    assert!(row.contains("read-only") && row.contains("$ marks"));
}
#[test]
fn proportional_thumb_and_code_metadata() {
    let mut s = state();
    for (w, rail) in [
        (40, "●━━━━"),
        (78, "━●━━━"),
        (100, "━━●━━"),
        (130, "━━━●━"),
        (160, "━━━━●"),
    ] {
        s.width = w;
        s.effective_width = w;
        let row = render(180, &s, false).0;
        assert!(
            row.contains(rail)
                && row.contains("Строка 3, столбец 12 · Rust · UTF-8 · LF · пробелы: 4")
                && !row.contains("Слов"),
            "{row}"
        );
    }
}

#[test]
fn all_segments_at_64() {
    use super::super::contribution::{OutlineKind, OutlineNode};
    struct All<'a>(&'a str);
    impl super::super::change_lane::ChangeProvider for All<'_> {
        fn line_change(&self, line: usize) -> Option<super::super::change_lane::LineChangeMark> {
            use super::super::change_lane::*;
            assert_eq!(line, 2);
            Some(LineChangeMark {
                kind: ChangeKind::Modified,
                stage: ChangeStage::Staged,
                changelist: Some(ChangeListRef {
                    color_slot: 1,
                    name: self.0.into(),
                    inactive: false,
                }),
            })
        }
    }
    impl EditorShellContribution for All<'_> {
        fn changes(&self) -> Option<&dyn super::super::change_lane::ChangeProvider> {
            Some(self)
        }
        fn wrap_policy(&self) -> super::super::contribution::WrapPolicy {
            super::super::contribution::WrapPolicy::Prose
        }
        fn status_segments(&self) -> Vec<StatusSegment> {
            use status_id::*;
            [
                (PATH, rank::PATH, "root / document / heading", None),
                (LANGUAGE, rank::NEVER, "Rust", Some("Rust")),
                (PROBLEMS, rank::NEVER, "X 3 · ! 1", Some("X3 !1")),
                (REVIEW, rank::NEVER, "Правки 1 из 10", Some("Правки")),
                (BLAME_CARET, rank::BLAME_CARET, "20.12.26 Editor", None),
                (SPELL, rank::SPELL, "Spelling", None),
                ("modes", rank::MODES, "Живой Исходник", Some("Живой")),
            ]
            .into_iter()
            .map(|(id, drop_rank, label, c)| StatusSegment {
                id,
                drop_rank,
                label: label.into(),
                compact: c.map(String::from),
                action: None,
            })
            .collect()
        }
        fn outline(&self) -> Vec<OutlineNode> {
            vec![OutlineNode {
                label: "Here".into(),
                key: "here".into(),
                kind: OutlineKind::Heading(1),
                lines: 0..4,
                bytes: 0..12,
                children: vec![],
            }]
        }
    }
    let mut s = state();
    s.telegram = Some((870, 1024, 3));
    s.selected_words = Some(45);
    s.no_wrap = true;
    s.show_all = true;
    for width in [64, 240, 320] {
        let area = Rect::new(0, 0, width, 1);
        let mut buf = Buffer::empty(area);
        let hits = draw_status_bar(area, &s, &All("Docs"), &theme(Tier::T3), &mut buf);
        let row = text(&buf);
        assert_eq!(row.matches("!").count(), 1);
        if width == 64 {
            assert_eq!(
                row.trim(),
                "3:12  45/98  Rust  870/1024  X3 !1  Правки  флажки 3 ▾"
            );
            assert!(hits.hits.iter().any(|(_, t)| *t == Target::FlagsMenu));
        } else {
            let expected = if width == 240 {
                "Docs · индекс"
            } else {
                "список: Docs · в индексе"
            };
            assert!(row.contains(expected), "{row}");
            assert!(row.contains("Заголовок 1 из 1"));
            assert!(row.contains("UTF-16: 870 / 1024"));
            assert!(!row.contains("не для Telegram"));
        }
    }
    s.mode = StatusBarMode::Quiet;
    for (tier, wide) in [(Tier::T0, false), (Tier::T3, true), (Tier::T3, false)] {
        let sep = if wide || tier == Tier::T0 { "|" } else { "·" };
        s.glyphs = ChromeGlyphs::for_config(tier, IconSet::Full, wide);
        let area = Rect::new(0, 0, 120, 1);
        let mut buf = Buffer::empty(area);
        let name = "Docs".repeat(60);
        draw_status_bar(area, &s, &All(&name), &theme(tier), &mut buf);
        let row = text(&buf);
        assert!(row.contains(&format!("{sep} индекс")), "{row}");
    }
}

#[test]
fn width_language_and_mode_spacing() {
    struct Injection;
    impl EditorShellContribution for Injection {
        fn wrap_policy(&self) -> WrapPolicy {
            WrapPolicy::Prose
        }
        fn status_segments(&self) -> Vec<StatusSegment> {
            let mut segments = Editor(true).status_segments();
            segments.push(StatusSegment {
                id: status_id::LANGUAGE,
                label: "Markdown › Rust".into(),
                compact: Some("Rust".into()),
                drop_rank: rank::NEVER,
                action: None,
            });
            segments
        }
    }
    for tier in [Tier::T0, Tier::T3] {
        let mut s = state();
        s.glyphs = ChromeGlyphs::for_config(tier, IconSet::Full, false);
        s.effective_width = 68;
        s.heading = None;
        s.unlocked = false;
        for w in [120, 80, 64] {
            let a = Rect::new(0, 0, w, 1);
            let mut b = Buffer::empty(a);
            draw_status_bar(a, &s, &Injection, &theme(tier), &mut b);
            let line = text(&b);
            let lang = if w == 64 {
                "Rust"
            } else if tier == Tier::T0 {
                "Markdown > Rust"
            } else {
                "Markdown › Rust"
            };
            assert!(
                line.contains(&format!("Слов: 98{}{lang}", s.separator())),
                "{line}"
            );
            assert!(
                line.ends_with(if tier == Tier::T0 {
                    "< 78 >"
                } else {
                    "◂ 78 (68) ▸"
                }),
                "{line}"
            );
            let mode = if line.contains("Чтение") {
                "Чтение"
            } else if tier == Tier::T0 {
                "[Живой]"
            } else {
                "Живой"
            };
            assert!(line.contains(&format!("  {mode}")), "{line}");
            if line.contains("3:12") {
                assert!(!line.contains("UTF-8"));
            }
        }
    }
}
#[test]
fn ruler_hints_keep_action_suffix() {
    for (width, hint) in [
        (
            80,
            "лист 86 (76) · текст 78 (68) · Tab · Ctrl+L · Esc: назад",
        ),
        (
            120,
            "лист 86 · текст 78 · Ctrl: только эта сторона · Esc: отменить",
        ),
    ] {
        let mut s = state();
        s.chrome_hint = Some(hint);
        assert_eq!(render(width, &s, true).0.trim(), hint);
    }
}

#[test]
fn ambiguous_wide_status_uses_single_cell_symbols() {
    let mut s = state();
    s.lang = UiLang::En;
    s.glyphs = ChromeGlyphs::for_config(Tier::T3, IconSet::Full, true);
    s.show_all = true;
    s.dirty = true;
    s.ribbon_hidden = true;
    for hint in [None, Some("• № ── · ┃ … ◂ ▸ ▾ ▼ ▲ ◆ ◇ ● ¶ ☐ ✓ ↪ ⇤ ⇥ ⊘ ⌕")]
    {
        s.chrome_hint = hint;
        let area = Rect::new(0, 0, 160, 1);
        let mut buf = Buffer::empty(area);
        draw_status_bar(area, &s, &Editor(false), &theme(Tier::T3), &mut buf);
        for cell in &buf.content {
            assert!(cell.symbol().width_cjk() <= 1, "{}", cell.symbol());
        }
    }
}
