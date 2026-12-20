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
pub(crate) trait ChangeProvider {
    /// Zero-based source line. A deletion sits at the bottom of its anchor row.
    fn line_change(&self, line: usize) -> Option<LineChangeMark>;
}

pub(crate) fn caret_status_segment(mark: &LineChangeMark, lang: UiLang) -> Option<StatusSegment> {
    let (label, compact) = if let Some(list) = &mark.changelist {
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
    Some(StatusSegment {
        label,
        compact: Some(compact),
        id: status_id::CHANGELIST,
        drop_rank: drop_rank::CHANGELIST,
        action: None,
    })
}

pub(crate) fn paint_cell(buf: &mut Buffer, x: u16, y: u16, mark: &LineChangeMark, theme: &Theme) {
    use ChangeKind::*;
    use ChangeStage::*;
    let glyph = if theme.tier() == Tier::T0 {
        match (mark.kind, mark.stage) {
            (Added, Unstaged) => "+",
            (Modified, Unstaged) => "~",
            (DeletedBetween, Unstaged) => "_",
            (Added, Staged) => "A",
            (Modified, Staged) => "M",
            (DeletedBetween, Staged) => "D",
        }
    } else if mark.kind == DeletedBetween {
        // Both stages use the same baseline; the caret status disambiguates staging.
        "▁"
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
            Modified => theme.change_modified_color(),
            DeletedBetween => theme.change_deleted_color(),
        }),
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
            let offset = 1 + u16::from(plan.lanes.fold);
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
            paint_cell(buf, x, y, &mark, theme);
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
                5 | 10 => DeletedBetween,
                _ => return None,
            };
            let stage = if matches!(line, 8..=10 | 15 | 19) {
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
            (10, "в индексе", "staged", "индекс", "staged"),
        ] {
            for (lang, label, short) in [(UiLang::Ru, ru, short_ru), (UiLang::En, en, short_en)] {
                let seg = caret_status_segment(&Fixture.line_change(line).unwrap(), lang).unwrap();
                assert_eq!(seg.id, "changelist");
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
                    plan.gutter.right() - 1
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
                            "▌▌▁▏▏▁▌▏┆┊"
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
                        paint_cell(&mut buf, x, 0, &mark, &theme);
                        assert_eq!(buf[(x, 0)].fg, theme.changelist_color(slot));
                    }
                }
            }
        }
    }
}
