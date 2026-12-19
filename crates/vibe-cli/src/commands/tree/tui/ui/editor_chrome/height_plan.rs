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
    pub telegram: bool,
    pub text: u16,
}

/// Reserve in priority order. A row outside the budget is equivalent to
/// shedding that row in reverse order, without allocating a row list.
pub(crate) fn plan(
    h: u16,
    ribbon: RibbonMode,
    ruler: RulerMode,
    top: u16,
    bottom: u16,
    search_open: bool,
    telegram_hint: bool,
) -> HeightPlan {
    let keybar = h >= 4;
    let search = search_open && h > 0;
    let telegram = telegram_hint && h >= 10;
    let mut text = h - u16::from(keybar) - u16::from(search) - u16::from(telegram);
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
    HeightPlan {
        keybar,
        status,
        tabs,
        top: t,
        bottom: b,
        commands,
        labels,
        ruler,
        search,
        telegram,
        text,
    }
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
            assert_eq!(plan(h, mode, ruler, 1, 1, false, false).text, n);
        }
        for t in 0..=4 {
            for bot in 0..=4 {
                for search in [false, true] {
                    for tg in [false, true] {
                        let mut last = 0;
                        for h in 4..=60 {
                            let p = plan(h, mode, ruler, t, bot, search, tg);
                            assert!(p.text >= last && (h < 6 || p.text >= 3), "{p:?}");
                            last = p.text;
                        }
                    }
                }
            }
        }
    }
}
