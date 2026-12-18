#![deny(unsafe_code)]
use super::super::{UiLang, WorkspaceApp, help_modal, quick_actions, settings_screen, shell};
use super::*;
use crate::commands::tree::tui::theme::{PaletteName, Theme, Tier};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{
    Event, KeyCode as K, KeyModifiers as M, MouseButton, MouseEvent, MouseEventKind,
};
use std::fs;

fn fixture(screen: Screen) -> (tempfile::TempDir, WorkspaceApp) {
    let root = tempfile::tempdir().unwrap();
    let mut app = WorkspaceApp::new(screen, None, root.path().to_owned(), None, true);
    app.lang = UiLang::En;
    (root, app)
}
fn send(app: &mut WorkspaceApp, event: Event) {
    let _ = shell::handle(&event, app).unwrap();
}
fn key(code: K) -> Event {
    Event::Key(KeyEvent::new(code, M::NONE))
}
fn open(app: &mut WorkspaceApp, q: &str) {
    let items = quick_actions::items(app);
    let s = &mut app.omni.search;
    s.open(app.active, true, items);
    for (category, target) in [
        (Category::Dir, Target::Dir { path: q.into() }),
        (
            Category::Repo,
            Target::Repo {
                repo: q.into(),
                scope: "global".into(),
            },
        ),
        (Category::Tree, Target::Tree(q.into())),
    ] {
        s.fallbacks.push(Item {
            title: q.into(),
            subtitle: "".into(),
            aliases: vec![],
            category,
            target,
        });
    }
    s.query = q.into();
    s.refresh();
}
fn frame(app: &mut WorkspaceApp, w: u16, h: u16) -> String {
    let mut b = Buffer::empty(Rect::new(0, 0, w, h));
    if app.help.open {
        help_modal::draw(b.area, &mut b, app)
    } else if app.navigation_open() {
        app.draw_navigation(b.area, &mut b)
    } else {
        app.draw_lifecycle(b.area, &mut b)
    }
    let mut out = String::new();
    for y in 0..h {
        for x in 0..w {
            out.push_str(b[(x, y)].symbol());
        }
        out.push('\n');
    }
    out
}
fn click(app: &mut WorkspaceApp, text: &str) {
    let f = frame(app, 120, 36);
    let (row, line) = f
        .lines()
        .enumerate()
        .find(|(_, l)| l.contains(text))
        .unwrap();
    let column = line.split_once(text).unwrap().0.chars().count() + 1;
    send(
        app,
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: column as u16,
            row: row as u16,
            modifiers: M::NONE,
        }),
    );
}
#[test]
fn complete_order_and_bilingual_ranking() {
    let (_root, mut app) = fixture(Screen::Worktrees);
    for lang in [UiLang::En, UiLang::Ru] {
        app.lang = lang;
        open(&mut app, "");
        let s = &mut app.omni.search;
        for tab in [0, s.tabs.len() - 1] {
            s.mouse_tab(tab);
            let ids = |s: &SearchState| {
                s.matches
                    .iter()
                    .filter_map(|m| m.item.catalog().map(|e| e.addr.clone()))
                    .collect::<Vec<_>>()
            };
            assert_eq!(ids(s), app.actions.order);
            let mut expected = None;
            for q in ["ctrl+k", "ctrl k", "^k"] {
                s.query = q.into();
                s.refresh();
                let actual = ids(s);
                assert!(!actual.is_empty());
                assert_eq!(actual, *expected.get_or_insert(actual.clone()));
                assert_eq!(s.matches[0].item.catalog().unwrap().group, 1);
                assert_eq!(actual[0].name(), "commit");
            }
            s.query.clear();
            s.refresh();
        }
        for q in [
            "ctrl+k",
            "ctrl k",
            "^k",
            "shift+f3",
            "ctrl+x",
            "Keyboard shortcuts",
            "Сочетания клавиш",
            "Удалить",
            "Удалить файлы",
        ] {
            open(&mut app, q);
            let s = &app.omni.search;
            assert!(s.matches[0].item.catalog().is_some(), "{q}");
            assert!(s.matches.iter().any(|m| m.item.category == Category::Dir));
            if q == "Keyboard shortcuts" || q == "Сочетания клавиш" {
                assert_eq!(
                    s.matches[0].item.catalog().unwrap().addr.name(),
                    "shortcuts"
                );
            }
        }
    }
}
#[test]
fn chord_matches_only_exact_then_extra_modifiers() {
    let (_root, mut app) = fixture(Screen::Worktrees);
    for q in ["ctrl+k", "ctrl k", "^k"] {
        open(&mut app, q);
        let bindings: Vec<_> = app
            .omni
            .search
            .matches
            .iter()
            .filter(|m| m.item.category == Category::Action)
            .map(|m| {
                let bindings = &m.item.catalog().unwrap().bindings;
                bindings
                    .iter()
                    .find(|b| *b == "Ctrl+K" || *b == "Ctrl+Shift+K")
                    .unwrap_or_else(|| panic!("unexpected bindings: {bindings:?}"))
                    .as_str()
            })
            .collect();
        assert_eq!(
            bindings,
            [
                "Ctrl+K",
                "Ctrl+K",
                "Ctrl+K",
                "Ctrl+Shift+K",
                "Ctrl+Shift+K",
                "Ctrl+Shift+K"
            ]
        );
    }
}

#[test]
fn query_shortcuts_follow_real_results() {
    let (_root, mut app) = fixture(Screen::Worktrees);
    for q in ["ctrl+k", "branch", "удалить"] {
        open(&mut app, q);
        let s = &mut app.omni.search;
        let mut items = s.items.clone();
        let mut repo = s.fallbacks[1].clone();
        repo.title = format!("real {q}");
        items.push(repo.clone());
        s.replace_items(items);
        let (real, shortcuts) = s.matches.split_at(s.matches.len() - 3);
        assert!(real.iter().any(|m| m.item == repo));
        assert!(real.iter().any(|m| m.item.catalog().is_some()));
        assert!(real.iter().all(|m| !s.fallbacks.contains(&m.item)));
        assert_eq!(
            shortcuts
                .iter()
                .map(|m| m.item.category)
                .collect::<Vec<_>>(),
            [Category::Dir, Category::Repo, Category::Tree]
        );
    }
}

#[test]
fn keyboard_and_click_roundtrip() {
    let (_root, mut app) = fixture(Screen::Worktrees);
    app.theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let q = "  Branch вЕтКа ";
    help_modal::open_with_query(&mut app, q);
    send(&mut app, key(K::F(1)));
    assert_eq!(app.omni.search.query, q);
    send(&mut app, Event::Key(KeyEvent::new(K::Char('k'), M::ALT)));
    assert!(app.help.open);
    click(&mut app, "[Search Everywhere · F1]");
    assert!(app.navigation_open());
    assert_eq!(app.omni.search.query, q);
    send(&mut app, key(K::Char('˚')));
    assert!(!app.help.open);
    for mouse in [false, true] {
        if mouse {
            click(&mut app, "[Shortcuts · F2]")
        } else {
            send(&mut app, key(K::F(2)))
        }
        assert!(app.help.open && !app.navigation_open());
        send(&mut app, key(K::F(1)));
        assert_eq!(app.omni.search.query, format!("{q}˚"));
    }
}
fn activate(app: &mut WorkspaceApp, group: &str, name: &str) {
    open(app, "");
    let s = &mut app.omni.search;
    s.selected = s
        .matches
        .iter()
        .position(|m| {
            m.item
                .catalog()
                .is_some_and(|e| e.addr.group() == group && e.addr.name() == name)
        })
        .unwrap();
    send(app, key(K::Enter));
}
#[test]
fn current_screen_menu_stays_enabled_during_search() {
    let (_root, mut app) = fixture(Screen::Worktrees);
    open(&mut app, "Worktree actions");
    // Rebuild against the open overlay, not the pre-open snapshot.
    open(&mut app, "Worktree actions");
    let action = app.omni.search.matches[0].item.catalog().unwrap();
    assert_eq!(action.addr.name(), "menu");
    assert!(!action.disabled, "{}", action.note);
    assert!(!frame(&mut app, 120, 36).contains("Finish the current input first"));
    send(&mut app, key(K::Enter));
    assert!(!app.navigation_open());
    assert!(app.worktrees.has_blocking_overlay());
}
#[test]
fn disabled_current_and_remote_execution() {
    let (_root, mut app) = fixture(Screen::Settings);
    settings_screen::activate(&mut app).unwrap();
    activate(&mut app, "core", "cache");
    assert!(app.navigation_open());
    assert!(frame(&mut app, 80, 24).contains("Select a local cache first"));
    send(&mut app, key(K::Esc));
    activate(&mut app, "vibe.prefs", "keyboard.probe");
    assert!(!app.navigation_open());
    assert!(app.keyboard_modal.take().is_some());
    activate(&mut app, "vibe.worktrees", "remove");
    assert_eq!(app.active, Screen::Worktrees);
    assert!(!app.navigation_open() && !app.worktrees.has_blocking_overlay());
}
#[test]
fn dangerous_requires_confirmation() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap().join("main");
    let leaf = root.with_file_name("leaf");
    fs::create_dir(&root).unwrap();
    let git = |args: &[&str]| {
        assert!(
            std::process::Command::new("git")
                .current_dir(&root)
                .args([
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@example.invalid",
                    "-c",
                    "commit.gpgsign=false"
                ])
                .args(args)
                .status()
                .unwrap()
                .success()
        )
    };
    git(&["init", "-qb", "main"]);
    git(&["commit", "--allow-empty", "-qm", "base"]);
    git(&["worktree", "add", "-qb", "topic", leaf.to_str().unwrap()]);
    let mut app = WorkspaceApp::new(Screen::Worktrees, None, root.clone(), None, true);
    app.lang = UiLang::En;
    app.refresh_worktrees(Some((root.join(".git"), leaf.clone())));
    let start = std::time::Instant::now();
    while app.worktrees.selected_worktree_path().as_ref() != Some(&leaf) {
        app.probe_tick();
        assert!(start.elapsed().as_secs() < 10);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    activate(&mut app, "vibe.worktrees", "purge");
    assert!(!app.navigation_open());
    let f = frame(&mut app, 120, 36);
    assert!(f.contains("Purge worktree permanently?"), "{f}");
    assert!(!app.jobs_open());
}
#[test]
fn search_frames() {
    let output = std::env::var_os("VIBE_SEARCH_CAPTURES").map(PathBuf::from);
    for (locale, lang) in [("en", UiLang::En), ("ru", UiLang::Ru)] {
        for (label, tier, sep) in [("T0", Tier::T0, "|"), ("T3", Tier::T3, "·")] {
            let (_root, mut app) = fixture(Screen::Worktrees);
            app.lang = lang;
            app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
            for (w, h) in [(120, 36), (80, 24)] {
                for (case, q) in [
                    ("branch", "branch"),
                    ("ctrl-k", "ctrl+k"),
                    ("delete-ru", "удалить"),
                    ("shortcuts", "shortcuts"),
                ] {
                    open(&mut app, q);
                    let f = frame(&mut app, w, h);
                    assert_eq!(f.lines().count(), h as usize);
                    assert!(f.lines().all(|l| l.chars().count() == w as usize));
                    quick_actions::assert_clean_label(&f);
                    assert!(!f.contains('\x1b') && !f.contains("action://"));
                    assert!(f.contains(&format!("[{} {sep} F2]", lang.tr("Shortcuts", "Клавиши"))));
                    if case == "shortcuts" {
                        assert!(
                            f.contains(lang.tr("Keyboard shortcuts", "Сочетания клавиш")),
                            "{f}"
                        );
                    }
                    if let Some(dir) = &output {
                        fs::write(
                            dir.join(format!("search-{case}-{locale}-{w}x{h}-{label}.txt")),
                            f,
                        )
                        .unwrap();
                    }
                }
            }
        }
    }
}
