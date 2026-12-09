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
            title: "😀Язык".into(),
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
    let matched = buf
        .content
        .iter()
        .find(|cell| cell.symbol() == "Я")
        .unwrap();
    assert!(matched.modifier.contains(Modifier::UNDERLINED));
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
        Target::Action(Action::Publish),
    ];
    for target in targets {
        assert!(target_hint(&target, UiLang::En).starts_with("Enter:"));
        assert!(target_hint(&target, UiLang::Ru).starts_with("Enter:"));
    }
}
