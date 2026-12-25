#![deny(unsafe_code)]
use super::super::search_everywhere::{Action, Item};
use super::*;

fn text(buf: &Buffer) -> String {
    buf.content.iter().map(|cell| cell.symbol()).collect()
}

fn state() -> SearchState {
    let mut state = SearchState::default();
    state.open(
        Screen::Repos,
        true,
        vec![Item {
            title: "Example package".into(),
            subtitle: "central · 1.0".into(),
            aliases: vec![],
            category: Category::Package,
            target: Target::Package {
                repo: "central".into(),
                scope: "s".into(),
                coordinate: "g/n@1".into(),
            },
        }],
    );
    state
}

#[test]
fn renders_category_title_subtitle_and_teleport_preview_in_both_languages() {
    for (lang, title, preview) in [
        (UiLang::En, "Search Everywhere", "open Package Card"),
        (UiLang::Ru, "Поиск везде", "открыть карточку пакета"),
    ] {
        let area = Rect::new(0, 0, 120, 32);
        let mut buf = Buffer::empty(area);
        draw(area, &mut buf, &state(), &Theme::default(), lang);
        let rendered = text(&buf);
        assert!(rendered.contains(title));
        assert!(rendered.contains("PKG"));
        assert!(rendered.contains("Example package"));
        assert!(rendered.contains("central"));
        assert!(rendered.contains(preview));
    }
}

#[test]
fn small_terminals_and_closed_states_render_without_panics() {
    for width in [0, 4, 8, 24, 67, 68] {
        for height in [0, 3, 6, 12, 16] {
            let area = Rect::new(0, 0, width, height);
            let mut buf = Buffer::empty(area);
            draw(area, &mut buf, &state(), &Theme::default(), UiLang::Ru);
        }
    }
    let area = Rect::new(0, 0, 80, 24);
    let mut buf = Buffer::empty(area);
    draw(
        area,
        &mut buf,
        &SearchState::default(),
        &Theme::default(),
        UiLang::En,
    );
    assert!(text(&buf).trim().is_empty());
}

#[test]
fn highlights_unicode_without_byte_column_assumptions() {
    use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let mut state = SearchState::default();
    state.open(
        Screen::Settings,
        false,
        vec![Item {
            title: "😀e\u{301}Язык".into(),
            subtitle: "Language".into(),
            aliases: vec![],
            category: Category::Setting,
            target: Target::Setting {
                page: "appearance".into(),
                key: Some("language".into()),
            },
        }],
    );
    state.handle(KeyEvent::new(KeyCode::Char('я'), KeyModifiers::NONE));
    let area = Rect::new(0, 0, 100, 26);
    let mut buf = Buffer::empty(area);
    draw(area, &mut buf, &state, &Theme::default(), UiLang::Ru);
    assert_eq!(state.matches[0].highlights, vec![(3, 4)]);
    let matched = buf
        .content
        .iter()
        .find(|cell| cell.symbol() == "Я")
        .unwrap();
    assert!(matched.modifier.contains(Modifier::UNDERLINED));
}

#[test]
fn selected_worktree_row_fills_border_to_border_and_keeps_selection_ink() {
    use super::super::{
        WorkspaceApp, search_worktrees::CheckoutIndex, tui_store::dir_meta_cache::DirMeta,
    };
    let mut state = SearchState::default();
    let path = std::path::PathBuf::from("/root");
    state.open(
        Screen::Worktrees,
        true,
        vec![Item {
            title: "Branch".into(),
            subtitle: String::new(),
            aliases: vec![],
            category: Category::Worktree,
            target: Target::Worktree {
                common_dir: "/git".into(),
                path: path.clone(),
            },
        }],
    );
    let mut app = WorkspaceApp::new(Screen::Worktrees, None, path.clone(), None, true);
    app.dir_cache.insert(DirMeta {
        path: path.clone(),
        git_common_dir: Some("/git".into()),
        worktree_branch: Some("Branch".into()),
        rainbow_slot: Some(7),
        ..Default::default()
    });
    state.checkouts = CheckoutIndex::collect(&app);
    let theme = Theme::default();
    let checkout = state.checkouts.containing(&path).unwrap();
    assert_ne!(
        state.checkouts.accent(checkout, &theme).fg,
        Some(theme.color(Role::Base))
    );
    let area = Rect::new(0, 0, 100, 24);
    let mut buf = Buffer::empty(area);
    draw(area, &mut buf, &state, &theme, UiLang::En);
    // 96x22 centered modal, one border cell and three rows above the results.
    for x in [3, 96] {
        assert_eq!(buf[(x, 5)].style().bg, theme.cursor_active().bg);
    }
    for (x, ch) in (14..).zip("Branch".chars()) {
        assert_eq!(buf[(x, 5)].symbol(), ch.to_string());
        assert_eq!(buf[(x, 5)].style().fg, Some(theme.color(Role::Base)));
    }
}

#[test]
fn preview_distinguishes_all_target_kinds() {
    let targets = [
        Target::Repo {
            repo: "r".into(),
            scope: "s".into(),
        },
        Target::Package {
            repo: "r".into(),
            scope: "s".into(),
            coordinate: "g/n@1".into(),
        },
        Target::Telegram {
            account: None,
            repo: None,
        },
        Target::Setting {
            page: "Palette".into(),
            key: Some("vibe.tree.palette".into()),
        },
        Target::Dir {
            path: "/root".into(),
        },
        Target::Worktree {
            common_dir: "/git".into(),
            path: "/root".into(),
        },
        Target::Tree("root".into()),
        Target::Torrent {
            info_hash: "hash".into(),
        },
        Target::Contrib {
            area: "area".into(),
            package: None,
        },
    ];
    let screens = [
        Screen::Repos,
        Screen::Repos,
        Screen::Network,
        Screen::Settings,
        Screen::Files,
        Screen::Worktrees,
        Screen::Tree,
        Screen::Network,
        Screen::Contribute,
    ];
    for lang in [UiLang::En, UiLang::Ru] {
        for (target, screen) in targets.iter().zip(screens) {
            let hint = target_hint(target, lang);
            assert!(
                hint.starts_with("Enter:") && hint.contains(&format!("[{}]", screen.digit())),
                "{hint}"
            );
        }
        let action = target_hint(&Target::Action(Action::Publish), lang);
        assert!(action.starts_with("Enter:") && !action.contains('['));
    }
}

#[test]
fn every_category_starts_titles_in_the_same_column() {
    let state = state();
    let mut hit = state.matches[0].clone();
    let mut column = None;
    for category in state.tabs.iter().flatten() {
        hit.item.category = *category;
        let mut buf = Buffer::empty(Rect::new(0, 0, 80, 1));
        draw_hit(
            buf.area,
            &mut buf,
            &hit,
            false,
            &state.checkouts,
            &Theme::default(),
            UiLang::En,
        );
        let row = text(&buf);
        assert!(row.contains(category.badge()), "{row}");
        let x = row.find(&hit.item.title).unwrap();
        assert_eq!(x, *column.get_or_insert(x), "{row}");
    }
}

#[test]
fn match_counter_agrees_with_number() {
    for (counts, expected) in [
        (&[1, 21][..], "совпадение"),
        (&[2, 3, 4, 22, 23, 24], "совпадения"),
        (&[0, 5, 11, 12, 13, 14, 25, 111, 112, 114], "совпадений"),
    ] {
        for &n in counts {
            assert_eq!(match_label(n, UiLang::Ru), expected, "{n}");
            assert_eq!(
                match_label(n, UiLang::En),
                if n == 1 { "match" } else { "matches" }
            );
        }
    }
}

mod viewport_tests {
    use super::*;
    use crate::commands::tree::tui::theme::{PaletteName, Tier};

    #[test]
    fn complete_active_tabs_and_original_click_indices() {
        let mut state = SearchState::default();
        state.open(Screen::Files, true, vec![]);
        assert!(state.tabs.len() > 5);
        for lang in [UiLang::En, UiLang::Ru] {
            for tier in [Tier::T0, Tier::T3] {
                let theme = Theme::new(PaletteName::MisanthropicDark, tier);
                for w in [120, 80, 64] {
                    for active in 0..state.tabs.len() {
                        state.mouse_tab(active);
                        let a = Rect::new(0, 0, w, 24);
                        let mut buf = Buffer::empty(a);
                        let mut hits = HitMap::default();
                        draw_with_hits(a, &mut buf, &state, &theme, lang, &mut hits);
                        let mut visible = vec![];
                        for y in 0..24 {
                            for x in 0..w {
                                if let Some(HitTarget::SearchTab(i)) = hits.hit(x, y) {
                                    visible.push((x, y, i.to_owned()));
                                }
                            }
                        }
                        assert!(visible.iter().any(|v| v.2 == active));
                        for group in visible.chunk_by(|a, b| a.2 == b.2) {
                            let label: String = group
                                .iter()
                                .map(|&(x, y, _)| buf[(x, y)].symbol())
                                .collect();
                            assert_eq!(
                                label,
                                format!(" {} ", tab_label(state.tabs[group[0].2], lang))
                            );
                        }
                        let &(x, y, index) = visible.last().unwrap();
                        let Some(HitTarget::SearchTab(clicked)) = hits.hit(x, y) else {
                            panic!()
                        };
                        state.mouse_tab(clicked.to_owned());
                        assert_eq!(state.tab_idx, index);
                        let line: String = (0..w).map(|x| buf[(x, y)].symbol()).collect();
                        assert_eq!(
                            line.contains(if tier == Tier::T0 { "<" } else { "‹" }),
                            visible[0].2 > 0
                        );
                        assert_eq!(
                            line.contains(if tier == Tier::T0 { ">" } else { "›" }),
                            index + 1 < state.tabs.len()
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn long_titles_leave_two_spaces_before_shortcuts_and_context() {
        let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
        let mut s = SearchState::default();
        s.open(
            Screen::Files,
            true,
            vec![Item {
                title: "Я".repeat(130),
                subtitle: "Alt+Backspace · Files".into(),
                category: Category::Dir,
                target: Target::Dir { path: ".".into() },
                aliases: vec![],
            }],
        );
        for w in [120, 80, 64] {
            let a = Rect::new(0, 0, w, 24);
            let mut buf = Buffer::empty(a);
            draw(a, &mut buf, &s, &theme, UiLang::Ru);
            let text: String = buf.content.iter().map(|c| c.symbol()).collect();
            assert!(text.contains("Я  Alt+Backspace  ·  Files"), "{text}");
        }
    }
}

#[test]
fn editor_paths_use_remaining_cells_at_64_columns() {
    use super::super::search_everywhere::{CatalogAction, EditorCommand};
    use crate::commands::tree::tui::theme::{PaletteName, Tier};
    let mut s = SearchState::default();
    let items = [
        ("Назад".to_owned(), "Alt+←", "F9 Ц Ф"),
        ("Курсив".to_owned(), "Ctrl+I", "F9 Р 2"),
        ("Я".repeat(35), "Ctrl+B", "F9 Р 1"),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (title, shortcut, path))| Item {
        title,
        subtitle: String::new(),
        aliases: vec![],
        category: Category::Action,
        target: Target::Action(Action::Catalog(CatalogAction {
            addr: vibe_actions::ActionAddr::new("vibe.editor", &format!("test{i}")).unwrap(),
            group: 0,
            disabled: false,
            note: String::new(),
            bindings: vec![],
            editor: Some(EditorCommand {
                shortcut: shortcut.into(),
                ribbon_path: path.into(),
            }),
        })),
    })
    .collect();
    s.open(Screen::Files, true, items);
    let a = Rect::new(0, 0, 64, 24);
    let mut b = Buffer::empty(a);
    draw(
        a,
        &mut b,
        &s,
        &Theme::new(PaletteName::MisanthropicDark, Tier::T3),
        UiLang::Ru,
    );
    let rows: Vec<String> = b
        .content
        .chunks(64)
        .map(|r| r.iter().map(|c| c.symbol()).collect())
        .collect();
    for (title, label) in [
        ("Назад", "Alt+← · F9 Ц Ф"),
        ("Курсив", "Ctrl+I · F9 Р 2"),
        ("ЯЯ", "Ctrl+B"),
    ] {
        assert!(
            rows.iter()
                .any(|r| r.contains(title) && r.contains(label) && !r.contains("F9 Р 1")),
            "{rows:?}"
        );
    }
}

#[test]
fn roster_hint_tracks_screen_digit() {
    for lang in [UiLang::Ru, UiLang::En] {
        assert_eq!(Category::Agents.screen(), Some(Screen::Agents));
        assert!(
            super::super::agents_search::hint(lang)
                .contains(&format!("[{}]", Screen::Agents.digit()))
        );
    }
}

#[test]
fn agent_chips_are_never_cut_in_half() {
    for (ascii, sep, dots) in [(true, "  |  ", "..."), (false, "  ·  ", "…")] {
        let full = format!("1м{sep}[remote]{sep}[project]");
        for cap in 3..30 {
            let detail = fit_agent_detail(full.clone(), cap, ascii);
            assert!(Span::raw(&detail).width() <= cap);
            assert_eq!(detail.matches('[').count(), detail.matches(']').count());
            assert!(detail == full || detail.ends_with(dots));
        }
    }
}

#[test]
fn log_hits_keep_distinct_titles_and_truncation_marks_before_provenance() {
    use crate::commands::tree::tui::theme::{PaletteName, Tier};
    for (tier, dots) in [(Tier::T0, "..."), (Tier::T3, "…")] {
        let t = Theme::new(PaletteName::RosePine, tier);
        for width in [64, 120] {
            let s = state();
            let r = Rect::new(0, 0, width, 1);
            let mut seen = std::collections::BTreeSet::new();
            for (i, prefix) in ["retry timeout", "retry passed", "retry queued"]
                .iter()
                .enumerate()
            {
                let mut b = Buffer::empty(r);
                let mut hit = s.matches[0].clone();
                hit.item.title = format!("{prefix}: {}", "延迟 ".repeat(55));
                hit.item.category = Category::Log;
                hit.item.subtitle = "auth-retry · turn 7".into();
                hit.highlights = vec![(0, 5)];
                draw_hit(r, &mut b, &hit, i == 0, &s.checkouts, &t, UiLang::En);
                let row = text(&b);
                let (title, provenance) = row.split_once("auth-retry").unwrap();
                assert!(
                    title.contains("LOG")
                        && title.contains(prefix)
                        && title.trim_end().ends_with(dots),
                    "{row}"
                );
                assert!(provenance.trim_end().ends_with("turn 7"));
                assert!(seen.insert(title.trim().to_owned()));
            }
        }
    }
}
