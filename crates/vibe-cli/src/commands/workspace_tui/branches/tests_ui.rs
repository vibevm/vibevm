#![deny(unsafe_code)]
use super::{tests::*, *};
use crate::commands::tree::tui::theme::{PaletteName, Tier};
use ratatui_core::{buffer::Buffer, layout::Rect};

fn screen(state: &BranchesState, width: u16, tier: Tier, lang: UiLang) -> String {
    let area = Rect::new(0, 0, width, 24);
    let theme = Theme::new(PaletteName::RosePine, tier);
    let mut buf = Buffer::empty(area);
    state.draw(area, &mut buf, &theme, lang);
    state.draw_overlay(area, &mut buf, &theme, lang, 2, false);
    (0..24)
        .map(|y| (0..width).map(|x| buf[(x, y)].symbol()).collect::<String>() + "\n")
        .collect()
}

#[test]
fn narrow_64x24_distinguishes_feature_clock_and_feature_maps() {
    let dir = repo();
    for branch in [
        "feature/clock",
        "feature/maps",
        "feature/very-long-shared-prefix/clock",
        "feature/very-long-shared-prefix/maps",
    ] {
        create(dir.path(), branch, "main");
    }
    let mut state = loaded(dir.path());
    select(&mut state, "feature/clock");
    for width in [64, 80, 120] {
        for tier in [Tier::T3, Tier::T0] {
            let text = screen(&state, width, tier, UiLang::Ru);
            for suffix in ["/clock", "/maps"] {
                assert_eq!(
                    text.lines().filter(|line| line.contains(suffix)).count(),
                    2,
                    "{text}"
                );
            }
            let bar = text.lines().last().unwrap().trim();
            for entry in ["F3: файлы", "F6: место", "F2: действия", "?: справка"]
            {
                assert!(bar.contains(entry), "{bar}");
            }
            assert!(bar.ends_with("?: справка"));
            if tier == Tier::T0 {
                assert!(
                    text.chars().all(|c| c.is_ascii()
                        || ('А'..='я').contains(&c)
                        || matches!(c, 'ё' | 'Ё')),
                    "{text}"
                );
            }
        }
    }
}

#[test]
fn empty_form_gives_reason_and_omits_submit_hint() {
    let mut s = BranchesState::new(Default::default());
    s.overlay = Some(BranchOverlay::Create {
        from_branch: "main".into(),
        name: String::new(),
        error: None,
    });
    let text = screen(&s, 64, Tier::T0, UiLang::Ru);
    assert!(
        text.contains("Создать ветку")
            && text.contains("Введите имя ветки")
            && !text.contains("Enter:"),
        "{text}"
    );
    if let Some(BranchOverlay::Create { name, .. }) = &mut s.overlay {
        name.push_str("topic");
    }
    let text = screen(&s, 64, Tier::T0, UiLang::Ru);
    assert!(text.contains("Enter: создать ветку"), "{text}");
}

#[test]
fn g4a_frozen_branch_tree_and_graph_exports_exist() {
    use super::super::branch_tree::{BranchTreeGroup, BranchTreeItem, BranchTreeModel};
    use super::super::log::graph::{GraphCommitInput, GraphLayouter, GraphRow};
    let mut layouter = GraphLayouter::new();
    let rows: Vec<GraphRow> = layouter.push_batch(&[GraphCommitInput {
        oid: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
        parents: vec![],
    }]);
    assert_eq!(rows.len(), 1);
    let model = BranchTreeModel::from_items(vec![BranchTreeItem {
        id: "refs/tags/v1.0.0".into(),
        group: BranchTreeGroup::Tags,
        label: "v1.0.0".into(),
        badge: None,
        delta: None,
        where_label: "aaaaaaa".into(),
        glyph_ascii: "t",
        glyph_unicode: "🏷",
        needs_alignment: false,
    }]);
    assert!(!model.is_empty());
}

#[test]
fn branch_cursor_follows_panel_focus() {
    let dir = repo();
    let mut state = loaded(dir.path());
    select(&mut state, "main");
    let area = Rect::new(0, 0, 120, 24);
    for tier in [Tier::T0, Tier::T3] {
        let t = Theme::new(PaletteName::RosePine, tier);
        for focus in [0, 1] {
            state.dual.focus = focus;
            let mut buf = Buffer::empty(area);
            state.draw(area, &mut buf, &t, UiLang::En);
            assert_eq!(buf[(1, 3)].symbol() == ">", tier == Tier::T0 && focus == 0);
            let expected = if focus == 0 {
                t.cursor_active()
            } else {
                t.cursor_inactive()
            };
            if let Some(bg) = expected.bg {
                for x in 1..59 {
                    assert_eq!(buf[(x, 3)].bg, bg, "column {x}");
                }
            }
        }
    }
}
