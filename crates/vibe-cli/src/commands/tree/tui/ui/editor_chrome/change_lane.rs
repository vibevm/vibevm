#![deny(unsafe_code)]
//! Source-line marks shared by the numbered gutter and the prose margin.
use super::{
    contribution::{StatusSegment, drop_rank, status_id},
    sheet::{MarginCells, SheetPlan},
};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::theme::{Theme, Tier},
};
use ratatui_core::buffer::Buffer;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChangeKind {
    Added,
    Modified,
    DeletedBetween,
    WhitespaceOnly,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChangeStage {
    Unstaged,
    Staged,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ChangeListRef {
    /// One-based palette slot, clamped to 1..=6 at projection.
    pub color_slot: u8,
    pub name: String,
    pub inactive: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LineChangeMark {
    pub kind: ChangeKind,
    pub stage: ChangeStage,
    pub changelist: Option<ChangeListRef>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ReviewState {
    pub has_changes: bool,
    /// Only HEAD and Index support staging changes.
    pub indexable: bool,
    pub changelists: bool,
}
pub(crate) trait ChangeProvider {
    fn checkbox(&self, _line: usize) -> Option<bool> {
        None
    }
    fn register_mark(&self, _line: usize, _x: u16, _y: u16, _checkbox: Option<u16>) {}
    fn review_state(&self) -> ReviewState {
        ReviewState::default()
    }
    /// Only the collapsed list selection owns inversion, never staging.
    fn selection_in_change(&self, _line: usize) -> bool {
        false
    }
    fn wide_ambiguous(&self) -> bool {
        false
    }
    /// Zero-based source line. A deletion sits at the bottom of its anchor row.
    fn line_change(&self, line: usize) -> Option<LineChangeMark>;
}

pub(crate) fn caret_status_segment(mark: &LineChangeMark, lang: UiLang) -> Option<StatusSegment> {
    let (mut label, mut compact) = if let Some(list) = &mark.changelist {
        let suffix = if list.inactive {
            lang.tr(" (inactive)", " (неакт.)")
        } else {
            ""
        };
        (
            format!("{}: {}{suffix}", lang.tr("list", "список"), list.name),
            list.name.clone(),
        )
    } else if mark.stage == ChangeStage::Staged {
        (
            lang.tr("staged", "в индексе").into(),
            lang.tr("staged", "индекс").into(),
        )
    } else {
        return None;
    };
    if mark.changelist.is_some() && mark.stage == ChangeStage::Staged {
        label.push_str(lang.tr(" · staged", " · в индексе"));
        compact.push_str(lang.tr(" · staged", " · индекс"));
    }
    Some(StatusSegment {
        label,
        compact: Some(compact),
        id: status_id::CHANGELIST,
        drop_rank: drop_rank::CHANGELIST,
        action: None,
    })
}

pub(crate) fn paint_cell(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    mark: &LineChangeMark,
    theme: &Theme,
    wide: bool,
) {
    paint_cell_with_selection(buf, x, y, mark, theme, wide, false);
}

pub(crate) fn paint_cell_with_selection(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    mark: &LineChangeMark,
    theme: &Theme,
    wide: bool,
    selected_in_change: bool,
) {
    use ChangeKind::*;
    use ChangeStage::*;
    use ratatui_core::style::Modifier;
    let glyph = if theme.tier() == Tier::T0 {
        match (mark.kind, mark.stage) {
            (WhitespaceOnly, Unstaged) => ".",
            (WhitespaceOnly, Staged) => "W",
            (Added, Unstaged) => "+",
            (Modified, Unstaged) => "~",
            (DeletedBetween, Unstaged) => "_",
            (Added, Staged) => "A",
            (Modified, Staged) => "M",
            (DeletedBetween, Staged) => "D",
        }
    } else if mark.kind == WhitespaceOnly {
        match mark.stage {
            Staged => "W",
            Unstaged if wide => ".",
            Unstaged => "·",
        }
    } else if mark.kind == DeletedBetween {
        match mark.stage {
            Staged => "D",
            Unstaged if wide => "_",
            Unstaged => "▁",
        }
    } else if mark.changelist.as_ref().is_some_and(|c| c.inactive) {
        match mark.stage {
            Unstaged => "┆",
            Staged => "┊",
        }
    } else {
        match mark.stage {
            Unstaged => "▌",
            Staged => "▏",
        }
    };
    let style = match &mark.changelist {
        Some(list) => theme.changelist_style(list.color_slot, list.inactive),
        None => theme.page().fg(match mark.kind {
            Added => theme.change_added_color(),
            Modified | WhitespaceOnly => theme.change_modified_color(),
            DeletedBetween => theme.change_deleted_color(),
        }),
    };
    let style = if selected_in_change {
        style.add_modifier(Modifier::REVERSED)
    } else {
        style.remove_modifier(Modifier::REVERSED)
    };
    buf.set_stringn(x, y, glyph, 1, style);
}

/// The iterator excludes wrap continuations and synthetic rows.
pub(crate) fn paint_column(
    buf: &mut Buffer,
    plan: SheetPlan,
    rows: impl IntoIterator<Item = (u16, usize)>,
    provider: &dyn ChangeProvider,
    theme: &Theme,
) {
    let x = if plan.gutter.width > 0 {
        if !plan.lanes.change {
            return;
        }
        if plan.merged {
            plan.gutter.x
        } else {
            let offset = 2 + u16::from(plan.lanes.fold);
            if offset > plan.gutter.width {
                return;
            }
            plan.gutter.right() - offset
        }
    } else {
        if !plan.lanes.change && plan.pad_left < 3 {
            return;
        }
        let Some(x) = MarginCells::new(&plan).change else {
            return;
        };
        x
    };
    for (y, line) in rows {
        if (plan.text.y..plan.text.bottom()).contains(&y)
            && buf.area.contains((x, y).into())
            && buf[(x, y)].symbol() == " "
            && let Some(mark) = provider.line_change(line)
        {
            let check = provider.checkbox(line).filter(|_| plan.lanes.checkbox);
            let left = plan.gutter.x;
            if let Some(on) = check {
                buf.set_string(left, y, if on { "[x]" } else { "[ ]" }, buf[(x, y)].style());
            }
            provider.register_mark(line, x, y, check.map(|_| left));
            paint_cell_with_selection(
                buf,
                x,
                y,
                &mark,
                theme,
                provider.wide_ambiguous(),
                plan.selection_in_change && provider.selection_in_change(line),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        contribution::{EditorShellContribution, LaneSet, WrapPolicy},
        sheet::{self, SheetSpec},
    };
    use super::*;
    use crate::commands::tree::tui::theme::PaletteName;
    use ChangeKind::*;
    use ChangeStage::*;
    use ratatui_core::{layout::Rect, style::Color};

    struct Fixture;
    impl EditorShellContribution for Fixture {
        fn wrap_policy(&self) -> WrapPolicy {
            WrapPolicy::Prose
        }
        fn changes(&self) -> Option<&dyn ChangeProvider> {
            Some(self)
        }
        fn left_lanes(&self) -> LaneSet {
            LaneSet {
                change: true,
                ..Default::default()
            }
        }
    }
    impl ChangeProvider for Fixture {
        fn line_change(&self, line: usize) -> Option<LineChangeMark> {
            let kind = match line {
                3 | 8 | 14 | 18 => Added,
                4 | 9 | 15 | 19 => Modified,
                5 | 10 | 20 => DeletedBetween,
                _ => return None,
            };
            let stage = if matches!(line, 8..=10 | 15 | 19 | 20) {
                Staged
            } else {
                Unstaged
            };
            let inactive = line >= 18;
            let changelist = (line >= 14).then(|| ChangeListRef {
                color_slot: if inactive { 2 } else { 1 },
                name: if inactive {
                    "Рефакторинг"
                } else {
                    "Docs"
                }
                .into(),
                inactive,
            });
            Some(LineChangeMark {
                kind,
                stage,
                changelist,
            })
        }
    }
    #[test]
    fn localized_caret_status() {
        for (line, ru, en, short_ru, short_en) in [
            (14, "список: Docs", "list: Docs", "Docs", "Docs"),
            (
                18,
                "список: Рефакторинг (неакт.)",
                "list: Рефакторинг (inactive)",
                "Рефакторинг",
                "Рефакторинг",
            ),
            (
                15,
                "список: Docs · в индексе",
                "list: Docs · staged",
                "Docs · индекс",
                "Docs · staged",
            ),
            (
                20,
                "список: Рефакторинг (неакт.) · в индексе",
                "list: Рефакторинг (inactive) · staged",
                "Рефакторинг · индекс",
                "Рефакторинг · staged",
            ),
            (10, "в индексе", "staged", "индекс", "staged"),
        ] {
            for (lang, label, short) in [(UiLang::Ru, ru, short_ru), (UiLang::En, en, short_en)] {
                let seg = caret_status_segment(&Fixture.line_change(line).unwrap(), lang).unwrap();
                assert_eq!(seg.id, "changelist");
                assert_eq!(seg.drop_rank, 3);
                assert_eq!(seg.label, label);
                assert_eq!(seg.compact.as_deref(), Some(short));
                assert!(caret_status_segment(&Fixture.line_change(3).unwrap(), lang).is_none());
            }
        }
    }
    #[test]
    fn staging_and_lists_in_both_columns() {
        let area = Rect::new(0, 0, 120, 36);
        for tier in [Tier::T0, Tier::T1, Tier::T2, Tier::T3] {
            let theme = Theme::new(PaletteName::MisanthropicDark, tier);
            for numbered in [false, true] {
                let mut lanes = Fixture.left_lanes();
                if numbered {
                    lanes.line_number_digits = 3;
                } else {
                    lanes.change = false;
                }
                let plan = sheet::plan_with_panels(
                    area,
                    SheetSpec {
                        text_width: 80,
                        pad_left: 5,
                        ..Default::default()
                    },
                    lanes,
                    &Default::default(),
                );
                let mut buf = Buffer::empty(area);
                let x = if numbered {
                    plan.gutter.right() - 2
                } else {
                    plan.page.x + 2
                };
                paint_column(
                    &mut buf,
                    plan,
                    (0..20).map(|i| (plan.text.y + i, i as usize)),
                    Fixture.changes().unwrap(),
                    &theme,
                );
                for ((i, color), glyph) in [3, 4, 5, 8, 9, 10, 14, 15, 18, 19]
                    .into_iter()
                    .zip([4, 5, 6, 4, 5, 6, 1, 1, 2, 2])
                    .zip(
                        if tier == Tier::T0 {
                            "+~_AMD+M+M"
                        } else {
                            "▌▌▁▏▏D▌▏┆┊"
                        }
                        .chars(),
                    )
                {
                    let cell = &buf[(x, plan.text.y + i)];
                    assert_eq!(cell.symbol(), glyph.to_string());
                    assert_eq!(cell.fg, theme.changelist_color(color));
                    if tier == Tier::T0 {
                        assert_eq!(cell.fg, Color::Reset);
                    }
                }
                for slot in 1..=6 {
                    for line in [14, 18] {
                        let mut mark = Fixture.line_change(line).unwrap();
                        mark.changelist.as_mut().unwrap().color_slot = slot;
                        paint_cell(&mut buf, x, 0, &mark, &theme, false);
                        assert_eq!(buf[(x, 0)].fg, theme.changelist_color(slot));
                    }
                }
            }
        }
    }

    #[test]
    fn glyph_and_inversion_matrix() {
        use ratatui_core::style::Modifier;
        for (kind, stage, ascii, color) in [
            (Added, Unstaged, "+", "▌"),
            (Modified, Unstaged, "~", "▌"),
            (DeletedBetween, Unstaged, "_", "▁"),
            (WhitespaceOnly, Unstaged, ".", "·"),
            (Added, Staged, "A", "▏"),
            (Modified, Staged, "M", "▏"),
            (DeletedBetween, Staged, "D", "D"),
            (WhitespaceOnly, Staged, "W", "W"),
        ] {
            for tier in [Tier::T0, Tier::T1, Tier::T2, Tier::T3] {
                let theme = Theme::new(PaletteName::ALL[0], tier);
                for wide in [false, true] {
                    let mut buf = Buffer::empty(Rect::new(0, 0, 1, 1));
                    for selected in [true, false] {
                        let mark = LineChangeMark {
                            kind,
                            stage,
                            changelist: selected.then(|| ChangeListRef {
                                name: "Docs".into(),
                                color_slot: 2,
                                inactive: false,
                            }),
                        };
                        paint_cell_with_selection(&mut buf, 0, 0, &mark, &theme, wide, selected);
                        let cell = &buf[(0, 0)];
                        let fallback = wide && matches!(kind, WhitespaceOnly | DeletedBetween);
                        assert_eq!(
                            cell.symbol(),
                            if tier == Tier::T0 || fallback {
                                ascii
                            } else {
                                color
                            }
                        );
                        assert_eq!(cell.modifier.contains(Modifier::REVERSED), selected);
                        if kind == WhitespaceOnly {
                            assert_eq!(
                                cell.fg,
                                if selected {
                                    theme.changelist_color(2)
                                } else {
                                    theme.change_modified_color()
                                }
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn deletion_width_and_ink() {
        use ratatui_core::style::Modifier;
        use unicode_width::UnicodeWidthStr;
        for name in PaletteName::ALL {
            for tier in [Tier::T0, Tier::T1, Tier::T2, Tier::T3] {
                let t = Theme::new(name, tier);
                for wide in [false, true] {
                    for slot in 0..=6 {
                        for inactive in [false, true] {
                            let mut mark = Fixture.line_change(20).unwrap();
                            mark.changelist = (slot != 0).then(|| ChangeListRef {
                                name: "Docs".into(),
                                color_slot: slot,
                                inactive,
                            });
                            for stage in [Staged, Unstaged] {
                                mark.stage = stage;
                                let mut b = Buffer::empty(Rect::new(0, 0, 2, 1));
                                paint_cell(&mut b, 0, 0, &mark, &t, wide);
                                let cell = &b[(0, 0)];
                                let g = cell.symbol();
                                assert_eq!(
                                    g,
                                    if stage == Staged {
                                        "D"
                                    } else if wide || tier == Tier::T0 {
                                        "_"
                                    } else {
                                        "▁"
                                    }
                                );
                                assert_eq!(if wide { g.width_cjk() } else { g.width() }, 1);
                                assert_eq!(
                                    cell.fg,
                                    if slot == 0 {
                                        t.change_deleted_color()
                                    } else {
                                        t.changelist_color(slot)
                                    }
                                );
                                assert!(
                                    !cell.modifier.intersects(Modifier::DIM | Modifier::REVERSED)
                                );
                                assert_eq!(b[(1, 0)].symbol(), " ");
                            }
                        }
                    }
                }
            }
        }
    }
}
