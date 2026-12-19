#![deny(unsafe_code)]
use super::{tests_views::*, *};
use crate::commands::tree::tui::theme::{PaletteName, Tier};
#[test]
fn whole_hints_all_views() {
    for tier in [Tier::T0, Tier::T3] {
        for lang in [UiLang::En, UiLang::Ru] {
            for (width, height) in [(120, 36), (80, 24), (64, 24)] {
                for (view, tree, columns) in [
                    (View::List, false, false),
                    (View::List, true, false),
                    (View::List, true, true),
                    (View::Bricks, false, false),
                    (View::Treemap, false, false),
                ] {
                    let mut a = app(3, tree);
                    a.lang = lang;
                    a.theme = Theme::new(PaletteName::RosePine, tier);
                    a.worktree_prefs.default_view = view;
                    a.worktrees.columns_mode = columns;
                    let b = draw(&mut a, width, height);
                    let bottom: String = (0..width).map(|x| b[(x, height - 1)].symbol()).collect();
                    let hits = &a.worktrees.layout.key_hits;
                    assert_eq!(hits.len(), 10, "{bottom}");
                    assert!(
                        hits.windows(2).all(|pair| pair[0].0.right() < pair[1].0.x),
                        "{bottom}"
                    );
                    for (i, (r, n)) in hits.iter().enumerate() {
                        assert_eq!(*n, i as u8 + 1);
                        assert_eq!(r.y, height - 1);
                        let text: String = (r.x..r.right()).map(|x| b[(x, r.y)].symbol()).collect();
                        if *n == 2 {
                            assert!(text.ends_with(lang.tr("Menu", "Меню")), "{bottom}");
                        }
                        if *n == 9 {
                            assert!(text.contains(lang.tr("Pull", "Верх")), "{bottom}");
                        }
                        assert!(
                            text.contains(&n.to_string())
                                && text.chars().skip(1).any(char::is_alphabetic),
                            "{text}"
                        );
                    }
                    assert!(bottom.ends_with(lang.tr("Quit", "Выход")), "{bottom}");
                }
            }
        }
    }
}
#[test]
fn distinguish_tile_suffixes() {
    for view in [View::Bricks, View::Treemap] {
        for width in [64, 80] {
            let mut a = app(2, false);
            a.worktree_prefs.default_view = view;
            a.worktree_prefs.right_pane_visible = true;
            for (n, tail) in a.worktrees.model.nodes.iter_mut().zip(["clock", "maps"]) {
                n.label = format!("very-long-prefix/feature/{tail}");
            }
            let b = draw(&mut a, width, 24);
            let text: String = b.content.iter().map(|c| c.symbol()).collect();
            assert!(text.contains("clock") && text.contains("maps"), "{text}");
        }
    }
}

#[test]
fn localized_menu_and_invalid_create() {
    for tier in [Tier::T0, Tier::T3] {
        let mut a = app(2, false);
        a.lang = UiLang::Ru;
        a.theme = Theme::new(PaletteName::RosePine, tier);
        let area = Rect::new(0, 0, 64, 24);
        let mut b = Buffer::empty(area);
        a.worktrees.overlay = Some(modals::WorktreeOverlay::Menu(0));
        a.draw_lifecycle(area, &mut b);
        let text: String = b.content.iter().map(|c| c.symbol()).collect();
        assert!(
            text.contains("ниже")
                && text.contains("прокрутка")
                && !text.contains("выше")
                && !text.contains("more"),
            "{text}"
        );
        if tier == Tier::T0 {
            assert!(!text.contains(['·', '↑', '↓', '╭', '…']), "{text}");
        }
        a.worktrees.overlay = None;
        a.worktrees.selector_prompt = Some(("bad branch".into(), None));
        let mut b = Buffer::empty(area);
        a.draw_lifecycle(area, &mut b);
        let text: String = b.content.iter().map(|c| c.symbol()).collect();
        assert!(
            text.contains("Введите допустимое") && !text.contains("Enter:"),
            "{text}"
        );
    }
}
#[test]
fn status_gap_and_remembered_cursor() {
    let mut a = app(2, true);
    a.lang = UiLang::En;
    a.worktree_prefs.default_view = View::List;
    a.worktrees.files_focus = true;
    let b = draw(&mut a, 64, 24);
    let r = a.worktrees.layout.tiles[0].rect;
    let row: String = (r.x..r.right()).map(|x| b[(x, r.y)].symbol()).collect();
    assert!(row.contains("  primary"), "{row}");
    for x in r.x..r.right() {
        assert_eq!(b[(x, r.y)].bg, a.theme.cursor_inactive().bg.unwrap());
    }
}

#[test]
fn equal_tails_keep_distinct_tile_identifiers() {
    let mut a = app(2, false);
    a.worktree_prefs.default_view = View::Bricks;
    for (i, node) in a.worktrees.model.nodes.iter_mut().enumerate() {
        node.label = format!("{i}/long-shared-component/shared");
    }
    let b = draw(&mut a, 64, 24);
    let titles: Vec<String> = a
        .worktrees
        .layout
        .tiles
        .iter()
        .map(|t| {
            let r = t.rect;
            (r.x..r.right()).map(|x| b[(x, r.y + 1)].symbol()).collect()
        })
        .collect();
    assert_ne!(titles[0], titles[1]);
    assert!(titles.iter().all(|t| t.contains("shared")));
}

#[test]
fn embedded_files_share_the_owner_hint_row() {
    for columns in [false, true] {
        let mut a = app(3, true);
        a.lang = UiLang::Ru;
        a.worktree_prefs.right_pane_visible = true;
        a.worktree_prefs.default_view = View::List;
        a.worktrees.columns_mode = columns;
        for focused in [false, true] {
            a.set_embedded_focus(focused);
            let b = draw(&mut a, 120, 36);
            let frame: String = b.content.iter().map(|c| c.symbol()).collect();
            assert_eq!(frame.matches("F10: Выход").count(), 1, "{frame}");
            let last: String = (0..120).map(|x| b[(x, 35)].symbol()).collect();
            assert!(
                last.contains(if focused {
                    "F3: Просмотр"
                } else {
                    "F2: Меню"
                }),
                "{last}"
            );
        }
    }
}
