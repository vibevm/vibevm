#![deny(unsafe_code)]
use crate::commands::tree::tui::settings::page_prefs::{RibbonMode, RulerMode};

#[derive(Clone, Copy, Debug)]
pub(crate) struct HeightPlan {
    pub keybar: bool,
    pub status: bool,
    pub tabs: bool,
    pub top: u16,
    pub bottom: u16,
    pub commands: u16,
    pub labels: bool,
    pub ruler: RulerMode,
    pub search: bool,
    pub problem_row: bool,
    pub bottom_panel: u16,
    pub text: u16,
}

pub(crate) fn plan(
    h: u16,
    ribbon: RibbonMode,
    ruler: RulerMode,
    top: u16,
    bottom: u16,
    search_open: bool,
    problem_row: bool,
) -> HeightPlan {
    plan_with_panel(
        h,
        ribbon,
        ruler,
        top,
        bottom,
        search_open,
        problem_row,
        false,
    )
}
/// Reserve in priority order. A row outside the budget is equivalent to
/// shedding that row in reverse order, without allocating a row list.
pub(crate) fn plan_with_panel(
    h: u16,
    ribbon: RibbonMode,
    ruler: RulerMode,
    top: u16,
    bottom: u16,
    search_open: bool,
    problem_row: bool,
    bottom_panel_pinned: bool,
) -> HeightPlan {
    let keybar = h >= 4;
    let search = search_open && h > 0;
    let problem_row = problem_row && h >= 10;
    let mut text = h - u16::from(keybar) - u16::from(search) - u16::from(problem_row);
    let mut take = |enabled: bool| {
        let yes = enabled && text > 3;
        text -= u16::from(yes);
        yes
    };
    let status = take(h >= 8);
    let tabs = take(h >= 12 && ribbon != RibbonMode::Hidden);
    let mut t = u16::from(take(h >= 14 && top > 0));
    let mut b = u16::from(take(h >= 16 && bottom > 0));
    let mut commands = u16::from(take(
        h >= 18 && matches!(ribbon, RibbonMode::Full | RibbonMode::Compact),
    ));
    for (threshold, upper, index) in [
        (20, true, 1),
        (22, false, 1),
        (24, true, 2),
        (28, false, 2),
        (30, true, 3),
        (36, false, 3),
    ] {
        let (count, limit) = if upper {
            (&mut t, top)
        } else {
            (&mut b, bottom)
        };
        *count += u16::from(take(h >= threshold && limit > index));
    }
    let ruler = if take(h >= 26 && ruler == RulerMode::Full) {
        RulerMode::Full
    } else if t > 0 && ruler != RulerMode::Off {
        RulerMode::Thin
    } else {
        RulerMode::Off
    };
    commands += u16::from(take(h >= 32 && ribbon == RibbonMode::Full));
    let labels = take(h >= 34 && ribbon == RibbonMode::Full);
    let bottom_panel = if bottom_panel_pinned {
        text.saturating_sub(12).min(8)
    } else {
        0
    };
    text -= bottom_panel;
    HeightPlan {
        bottom_panel,
        keybar,
        status,
        tabs,
        top: t,
        bottom: b,
        commands,
        labels,
        ruler,
        search,
        problem_row,
        text,
    }
}

pub(crate) fn can_pin_bottom_panel(
    h: u16,
    ribbon: RibbonMode,
    ruler: RulerMode,
    top: u16,
    bottom: u16,
    search_open: bool,
    problem_row: bool,
) -> bool {
    h >= 30
        && plan_with_panel(
            h,
            ribbon,
            ruler,
            top,
            bottom,
            search_open,
            problem_row,
            false,
        )
        .text
            >= 20
}
#[test]
fn exact_rows_and_monotonicity() {
    use RibbonMode::*;
    for (mode, ruler, a, b) in [
        (Full, RulerMode::Full, 18, 27),
        (Compact, RulerMode::Thin, 18, 30),
        (Tabs, RulerMode::Thin, 19, 31),
        (Hidden, RulerMode::Off, 20, 32),
    ] {
        for (h, n) in [(24, a), (36, b)] {
            assert_eq!(
                plan_with_panel(h, mode, ruler, 1, 1, false, false, false).text,
                n
            );
        }
        for t in 0..=4 {
            for bot in 0..=4 {
                for search in [false, true] {
                    for tg in [false, true] {
                        for pinned in [false, true] {
                            let mut last = 0;
                            for h in 4..=60 {
                                let p = plan_with_panel(h, mode, ruler, t, bot, search, tg, pinned);
                                assert!(p.bottom_panel == 0 || p.text >= 12);
                                if pinned
                                    && can_pin_bottom_panel(h, mode, ruler, t, bot, search, tg)
                                {
                                    assert_eq!(p.bottom_panel, 8);
                                }
                                assert!(p.text >= last && (h < 6 || p.text >= 3), "{p:?}");
                                last = p.text;
                            }
                        }
                    }
                }
            }
        }
    }
}
