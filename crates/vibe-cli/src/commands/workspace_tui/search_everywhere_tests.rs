#![deny(unsafe_code)]
use super::*;

fn item(title: &str, category: Category) -> Item {
    let target = match category {
        Category::Package => Target::Package {
            repo: title.into(),
            scope: "s".into(),
            coordinate: "g/n@1".into(),
        },
        Category::Repo => Target::Repo {
            repo: title.into(),
            scope: "s".into(),
        },
        Category::Telegram => Target::Telegram {
            account: Some(title.into()),
            repo: None,
        },
        Category::Setting => Target::Setting {
            page: title.into(),
            key: None,
        },
        Category::Worktree => Target::Worktree {
            common_dir: title.into(),
            path: title.into(),
        },
        Category::Dir => Target::Dir { path: title.into() },
        Category::Tree => Target::Tree(title.into()),
        Category::Contrib => Target::Contrib {
            area: title.into(),
            package: None,
        },
        Category::Agents | Category::Clip | Category::Log => unreachable!(),
        Category::Action => Target::Action(Action::Refresh),
    };
    Item {
        title: title.into(),
        subtitle: String::new(),
        aliases: vec![],
        category,
        target,
    }
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn type_query(state: &mut SearchState, query: &str) {
    for ch in query.chars() {
        state.handle(key(KeyCode::Char(ch)));
    }
}

#[test]
fn opens_with_context_for_every_screen_and_hides_absent_tree_tab() {
    for screen in [
        Screen::Tree,
        Screen::Repos,
        Screen::Network,
        Screen::Contribute,
        Screen::Settings,
    ] {
        let mut state = SearchState::default();
        state.open(screen, false, vec![]);
        assert!(state.is_open());
        assert_eq!(state.context, screen);
        assert_eq!(state.tabs.len(), 12);
        assert!(state.tabs.contains(&Some(Category::Log)));
        assert!(state.tabs.contains(&Some(Category::Clip)));
        assert!(!state.tabs.contains(&Some(Category::Tree)));
        state.open(screen, true, vec![]);
        assert_eq!(state.tabs.len(), 13);
    }
}

#[test]
fn cycles_tabs_both_directions_and_filters() {
    let mut state = SearchState::default();
    state.open(
        Screen::Repos,
        true,
        vec![item("pkg", Category::Package), item("repo", Category::Repo)],
    );
    state.handle(key(KeyCode::Tab));
    assert_eq!(state.matches.len(), 1);
    assert_eq!(state.matches[0].item.category, Category::Package);
    state.handle(key(KeyCode::BackTab));
    assert_eq!(state.matches.len(), 2);
    state.handle(key(KeyCode::BackTab));
    assert_eq!(state.tabs[state.tab_idx], Some(Category::Action));
    assert!(state.matches.is_empty());
}

#[test]
fn context_boost_breaks_score_ties_only() {
    let mut state = SearchState::default();
    state.open(
        Screen::Settings,
        true,
        vec![
            item("same", Category::Repo),
            item("same", Category::Setting),
        ],
    );
    type_query(&mut state, "same");
    assert_eq!(state.matches[0].item.category, Category::Setting);
    state.open(
        Screen::Repos,
        true,
        vec![
            item("x settings", Category::Repo),
            item("settings", Category::Setting),
        ],
    );
    type_query(&mut state, "settings");
    assert_eq!(state.matches[0].item.category, Category::Setting);
}

#[test]
fn empty_query_suggests_context_and_keeps_eight_distinct_recents() {
    let items = (0..10)
        .map(|i| item(&format!("repo {i}"), Category::Repo))
        .collect::<Vec<_>>();
    let mut state = SearchState::default();
    for selected in 0..10 {
        state.open(Screen::Tree, false, items.clone());
        type_query(&mut state, &selected.to_string());
        assert!(matches!(
            state.handle(key(KeyCode::Enter)),
            SearchOutcome::Selected { .. }
        ));
        state.accept(state.selected_item().unwrap().target.clone());
        assert!(!state.is_open());
    }
    assert_eq!(state.recents.len(), 8);
    state.open(Screen::Tree, false, items.clone());
    assert_eq!(state.matches[0].item.title, "repo 9");
    assert_eq!(state.matches.iter().filter(|hit| hit.recent).count(), 8);
    state.handle(key(KeyCode::Enter));
    assert_eq!(state.recents.len(), 8);
    state.open(
        Screen::Tree,
        true,
        vec![item("repo", Category::Repo), item("node", Category::Tree)],
    );
    assert_eq!(state.matches[0].item.category, Category::Tree);
    state.handle(key(KeyCode::Esc));
    assert!(!state.is_open());
    assert_eq!(state.recents.len(), 8);
}

#[test]
fn selected_targets_are_not_modified_by_search() {
    for category in [
        Category::Package,
        Category::Repo,
        Category::Telegram,
        Category::Setting,
        Category::Tree,
        Category::Contrib,
        Category::Action,
    ] {
        let entry = item("target", category);
        let mut state = SearchState::default();
        state.open(Screen::Tree, true, vec![entry.clone()]);
        assert_eq!(
            state.handle(key(KeyCode::Enter)),
            SearchOutcome::Selected {
                target: entry.target.clone(),
                activation: Activation::Primary
            }
        );
        state.accept(entry.target);
        assert!(!state.is_open());
    }
}

#[test]
fn unicode_queries_highlight_source_byte_boundaries_and_backspace_is_safe() {
    let mut state = SearchState::default();
    state.open(
        Screen::Settings,
        false,
        vec![item("Язык интерфейса", Category::Setting)],
    );
    type_query(&mut state, "ЯЗЫК");
    assert_eq!(state.matches.len(), 1);
    let hit = &state.matches[0];
    assert_eq!(
        hit.highlights
            .iter()
            .flat_map(|&(s, e)| hit.item.title.chars().skip(s).take(e - s))
            .collect::<String>(),
        "Язык"
    );
    state.handle(key(KeyCode::Backspace));
    assert_eq!(state.query, "ЯЗЫ");
    let (_, ranges) = fuzzy("İstanbul", "i").unwrap();
    assert_eq!(ranges, vec![(0, 2)]);
    assert_eq!(&"İstanbul"[ranges[0].0..ranges[0].1], "İ");
}

#[test]
fn bilingual_aliases_and_multiple_tokens_search_across_fields() {
    let mut entry = item("Language", Category::Setting);
    entry.aliases = vec!["язык русский".into()];
    entry.subtitle = "settings page".into();
    let mut state = SearchState::default();
    state.open(Screen::Repos, false, vec![entry]);
    type_query(&mut state, "РУССКИЙ page");
    assert_eq!(state.matches.len(), 1);
    assert!(state.matches[0].highlights.is_empty());
    type_query(&mut state, " absent");
    assert!(state.matches.is_empty());
    assert_eq!(state.handle(key(KeyCode::Enter)), SearchOutcome::Changed);
    assert!(state.is_open());
}

#[test]
fn fuzzy_prefers_contiguous_matches_over_scattered_and_handles_wide_chars() {
    assert!(fuzzy("axxxbxxxc", "abc").unwrap().0 < fuzzy("abc", "abc").unwrap().0);
    assert_eq!(fuzzy("😀中Repo", "中r").unwrap().1, vec![(4, 7), (7, 8)]);
    assert!(fuzzy("abc", "z").is_none());
    assert!(fuzzy("x", "xx").is_none());
}

#[test]
fn async_replacement_preserves_query_tab_context_and_selected_target() {
    let mut state = SearchState::default();
    let a = item("repo alpha", Category::Repo);
    let b = item("repo beta", Category::Repo);
    state.open(Screen::Network, false, vec![a.clone(), b.clone()]);
    state.handle(key(KeyCode::Tab));
    state.handle(key(KeyCode::Tab));
    type_query(&mut state, "repo");
    state.handle(key(KeyCode::Down));
    let target = state.selected_item().unwrap().target.clone();
    state.replace_items(vec![b, item("repo other", Category::Repo), a]);
    assert_eq!(state.query, "repo");
    assert_eq!(state.tabs[state.tab_idx], Some(Category::Repo));
    assert_eq!(state.context, Screen::Network);
    assert_eq!(state.selected_item().unwrap().target, target);
    state.replace_items(vec![]);
    assert_eq!(state.selected, 0);
}

#[test]
fn release_and_control_chords_are_not_query_input() {
    let mut state = SearchState::default();
    state.open(Screen::Repos, false, vec![]);
    let mut released = key(KeyCode::Char('x'));
    released.kind = KeyEventKind::Release;
    assert_eq!(state.handle(released), SearchOutcome::Ignored);
    assert_eq!(
        state.handle(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL)),
        SearchOutcome::Ignored
    );
    type_query(&mut state, "abc");
    state.handle(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    assert!(state.query.is_empty());
    state.handle(key(KeyCode::Esc));
    assert_eq!(
        state.handle(key(KeyCode::Char('x'))),
        SearchOutcome::Ignored
    );
}
