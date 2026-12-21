#![deny(unsafe_code)]
use super::super::change_lane::ReviewState;
use super::*;

pub(crate) fn review_groups(lang: UiLang, state: ReviewState) -> Vec<Group> {
    let t = |en, ru| tr(lang, en, ru);
    let navigation = commands!("editor.shell"; 'P':"review.prev", 'N':"review.next", 'H':"review.popup", 'L':"blame.toggle");
    let mut change = commands!("editor.shell"; 'A':"review.accept", 'R':"review.reject", 'D':"review.accept.next", 'U':"review.unstage");
    let mut file = commands!("editor.shell"; 'Y':"review.accept.all", 'X':"review.reject.all");
    if state.changelists {
        file.insert(
            1,
            command('M', "action://vibe.editor.shell/review.move-changelist"),
        );
    }
    for c in change.iter_mut().chain(&mut file) {
        let reason = if !state.has_changes {
            Some(t("No changes", "Нет изменений"))
        } else if !state.indexable && !c.action.ends_with("/review.reject") {
            Some(t("Requires HEAD or Index", "Нужна база HEAD или индекс"))
        } else {
            None
        };
        c.disabled_reason = reason.map(str::to_owned);
    }
    vec![
        group(t("Navigation", "Переход"), navigation),
        group(t("Change", "Правка"), change),
        group(t("File", "Файл"), file),
        group(
            t("View", "Показ"),
            commands!("editor.shell"; 'F':"review.show.final",'V':"review.show.review",'O':"review.show.original"),
        ),
        group(
            t("Base", "База"),
            commands!("editor.shell"; 'G':"review.base.head",'I':"review.base.index",'T':"review.base.branch",'E':"review.base.revision",'S':"review.base.history",'K':"review.base.disk"),
        ),
    ]
}

#[test]
fn review_groups_gate_mutations_and_list_visibility() {
    let empty = review_groups(UiLang::En, ReviewState::default());
    assert!(
        empty[1..3]
            .iter()
            .flat_map(|g| &g.commands)
            .all(|c| c.disabled_reason.is_some())
    );
    assert_eq!(empty[2].commands.len(), 2);
    let mut state = ReviewState {
        has_changes: true,
        indexable: false,
        changelists: true,
    };
    let other = review_groups(UiLang::Ru, state);
    assert_eq!(other[1].label, "Правка");
    assert!(
        other[2].commands[1]
            .action
            .ends_with("/review.move-changelist")
    );
    for c in other[1..3].iter().flat_map(|g| &g.commands) {
        assert_eq!(
            c.disabled_reason.is_none(),
            c.action.ends_with("/review.reject")
        );
    }
    state.indexable = true;
    let mut tips = std::collections::HashSet::new();
    for c in review_groups(UiLang::Ru, state)
        .iter()
        .flat_map(|g| &g.commands)
    {
        assert!(c.disabled_reason.is_none());
        assert!(tips.insert(c.keytip.ru));
    }
    assert_eq!(tip('R').ru, 'К');
}

#[test]
fn review_core_commands_fit_full_ribbon() {
    use super::super::{
        glyphs::ChromeGlyphs, height_plan::plan, ribbon::RibbonHit, ribbon_render::RibbonView,
        ribbon_tests,
    };
    use crate::commands::tree::tui::{
        settings::page_prefs::{IconSet, KeyTipsMode, RibbonMode, RulerMode},
        theme::{PaletteName, Theme, Tier},
    };
    use ratatui_core::{buffer::Buffer, layout::Rect};
    let area = Rect::new(0, 0, 120, 36);
    for changelists in [false, true] {
        for lang in [UiLang::Ru, UiLang::En] {
            let mut s = ribbon_tests::state();
            s.tabs[1] = tab(
                'R',
                "Review",
                review_groups(
                    lang,
                    ReviewState {
                        indexable: true,
                        has_changes: true,
                        changelists,
                    },
                ),
            );
            let mut buf = Buffer::empty(area);
            RibbonView {
                area,
                plan: &plan(36, RibbonMode::Full, RulerMode::Off, 0, 0, false, false),
                theme: &Theme::new(PaletteName::RosePine, Tier::T3),
                glyphs: &ChromeGlyphs::for_config(Tier::T3, IconSet::Full, false),
                lang,
                filename: "doc.md",
                tips: KeyTipsMode::Tabs,
                macos_option_no: false,
            }
            .draw(&mut s, &mut buf);
            let commands: Vec<_> = s.tabs[1]
                .groups
                .iter()
                .flat_map(|g| &g.commands)
                .map(|c| c.action)
                .collect();
            assert_eq!(s.tabs[1].groups.len(), 5);
            assert!(!commands.contains(&"action://vibe.editor.shell/review.restore"));
            assert_eq!(
                commands
                    .iter()
                    .filter(|a| a.ends_with("/review.reject"))
                    .count(),
                1
            );
            let rendered = buf.content.iter().map(|c| c.symbol()).collect::<String>();
            assert!(!rendered.contains('»'), "{rendered}");
            for (i, action) in commands.iter().enumerate() {
                s.focus = super::super::ribbon::RibbonFocus::TabBody { item_idx: i };
                let hint = s.status_hint(lang, false, false).unwrap();
                assert!(
                    hint.contains("F9 ")
                        && !hint.contains("run editor command")
                        && !hint.contains("выполнить команду"),
                    "{action}: {hint}"
                );
                if lang == UiLang::Ru && i < 4 {
                    assert!(
                        hint.contains(["Alt+PgUp", "Alt+PgDn", "Alt+Shift+R", "Alt+B"][i]),
                        "{hint}"
                    );
                }
                assert!(
                    s.hits.iter().any(|(_, h)| *h == RibbonHit::Item(i)),
                    "missing {i}"
                );
            }
        }
    }
}
