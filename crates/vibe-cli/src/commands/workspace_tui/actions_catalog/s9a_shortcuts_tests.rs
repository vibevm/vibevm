#![deny(unsafe_code)]
use super::{ActionAddr, Key, UserKeymapState};
use crate::commands::workspace_tui::{
    Screen, WorkspaceApp,
    agents_browser::Preview,
    agents_pult,
    agents_stage::{
        hint_mode::Hit,
        layout::{Axis, Tree},
    },
    shell, shortcuts_view,
};
use ratatui_crossterm::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use std::path::Path;
use vibe_agents::browser::{LoadState, session};

fn fixture(root: &Path, name: &str) -> WorkspaceApp {
    let screen = if name == "sleeping" {
        Screen::Worktrees
    } else {
        Screen::Agents
    };
    let mut app = WorkspaceApp::new(screen, None, root.into(), None, true);
    if screen == Screen::Agents {
        agents_pult::seed_browser(&mut app);
        let p = &mut app.roster.pult;
        let s = &mut p.stage;
        let id = s.layout.current().unwrap().clone();
        let current = s.sessions.get_mut(&id).unwrap();
        current.session_id = "session-17".into();
        current.consent = None;
        current.root = root.into();
        s.status.clear();
        if name.starts_with("chat.") {
            p.conversations.entry(id.clone()).or_default().open = true;
        }
        if name == "pane.paste" {
            s.enter();
            assert!(s.agent);
        }
        if name.starts_with("browser.") || name == "tabs.new.browser" {
            let tree = root.to_str().unwrap();
            p.browser = Preview::for_session(root.into(), tree);
            s.link = Some(Hit {
                target: s.target(&id),
                raw: String::new(),
                slot: 1,
                x: 0,
                y: 0,
                label: "browser:tab".into(),
                picked: false,
            });
            session::transaction(root, tree, |_, s| {
                s.tabs = Default::default();
                let tab = s
                    .tabs
                    .open("https://example.com/first", None, 0)
                    .unwrap()
                    .unwrap();
                let page = s.tabs.page(tab).unwrap();
                page.navigate("https://example.com/second", false).unwrap();
                if name == "browser.forward" {
                    page.back(root).unwrap();
                }
                page.inspector = true;
                page.stop();
                s.pages.entry(tab).or_default();
            })
            .unwrap();
        }
    }
    app.user_keymap = UserKeymapState::from_path(root.join("keymap.toml"), &app.actions);
    app
}
fn changed(app: &WorkspaceApp, root: &Path, name: &str) -> bool {
    if name == "sleeping" {
        return app.sleeping_hidden();
    }
    let p = &app.roster.pult;
    let s = &p.stage;
    let id = s.layout.current().unwrap();
    let current = &s.sessions[id];
    match name {
        "stage.split.down" => matches!(
            s.layout.view.tree,
            Tree::Split {
                dir: Axis::Down,
                ..
            }
        ),
        "stage.split.right" => matches!(
            s.layout.view.tree,
            Tree::Split {
                dir: Axis::Across,
                ..
            }
        ),
        "stage.pane.title.set" => s
            .dialog
            .as_ref()
            .is_some_and(|d| d.rename.as_ref() == Some(&current.title)),
        "stage.pane.title.clear" => current.title.is_empty(),
        "pane.select.all" => current.display.selection.is_some_and(|sel| {
            let t = current.terminal.as_ref().unwrap().lock().unwrap();
            sel.0 == (0, 0) && sel.1 == (t.grid().rows.len() - 1, t.grid().cols - 1)
        }),
        "pane.paste" => matches!(
            s.status.as_str(),
            "Clipboard unavailable" | "Буфер обмена недоступен"
        ),
        "pane.copy.session.id" => {
            s.status
                == app.lang.tr(
                    "Cannot copy session ID",
                    "Не удалось скопировать идентификатор сеанса",
                )
                || s.status.starts_with(app.lang.tr("clipboard:", "буфер:"))
        }
        "chat.find" => p.conversations[id].find.is_some(),
        "chat.terminal" => s.agent && !p.conversations[id].open,
        _ => {
            let mut session = session::read(root, root.to_str().unwrap()).unwrap();
            if name == "tabs.new.browser" {
                return session.tabs.list().count() == 2;
            }
            let page = session.tabs.page(1).unwrap();
            match name {
                "browser.find" => page.find.as_ref().is_some_and(|f| f.focused),
                "browser.back" => page.url().ends_with("/first"),
                "browser.forward" => page.url().ends_with("/second"),
                "browser.reload" | "browser.hard.reload" => {
                    page.load == LoadState::Reloading
                        && page.inspector == (name == "browser.reload")
                        && !session.pages.contains_key(&1)
                }
                "browser.show.history" => page
                    .address
                    .as_ref()
                    .is_some_and(|bar| bar.suggestions.len() == 2),
                _ => panic!("{name}"),
            }
        }
    }
}
fn witness(id: &str) {
    let &(_, group, name) = shortcuts_view::aliases::ACTIONS
        .iter()
        .find(|row| row.0 == id)
        .unwrap();
    let addr = ActionAddr::new(group, name).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let press = |n| Event::Key(KeyEvent::new(KeyCode::F(n), KeyModifiers::CONTROL));
    for n in [8, 9] {
        let mut app = fixture(root, name);
        let label = format!("Ctrl+F{n}");
        app.user_keymap
            .replace_primary(&app.actions, &addr, Key::parse(&label).unwrap(), false)
            .unwrap();
        assert!(
            std::fs::read_to_string(root.join("settings.toml"))
                .unwrap()
                .contains(&label)
        );
        app.user_keymap = UserKeymapState::from_path(root.join("keymap.toml"), &app.actions);
        assert!(!changed(&app, root, name), "{id} baseline");
        if n == 9 {
            let _ = shell::handle(&press(8), &mut app).unwrap();
            assert!(!changed(&app, root, name), "{id} old key");
        }
        let _ = shell::handle(&press(n), &mut app).unwrap();
        assert!(changed(&app, root, name), "{id} {label}");
        if name == "chat.terminal" {
            let _ = shell::handle(&press(n), &mut app).unwrap();
            let p = &app.roster.pult;
            assert!(!p.stage.agent && p.conversations[p.stage.layout.current().unwrap()].open);
        }
    }
}

// witness: KEY-TABS-NEW-BROWSER
#[test]
fn tabs_new_browser() {
    witness("KEY-TABS-NEW-BROWSER");
}

// witness: KEY-BROWSER-FIND
#[test]
fn browser_find() {
    witness("KEY-BROWSER-FIND");
}

// witness: KEY-BROWSER-BACK
#[test]
fn browser_back() {
    witness("KEY-BROWSER-BACK");
}

// witness: KEY-BROWSER-FORWARD
#[test]
fn browser_forward() {
    witness("KEY-BROWSER-FORWARD");
}

// witness: KEY-BROWSER-RELOAD
#[test]
fn browser_reload() {
    witness("KEY-BROWSER-RELOAD");
}

// witness: KEY-BROWSER-HARD-RELOAD
#[test]
fn browser_hard_reload() {
    witness("KEY-BROWSER-HARD-RELOAD");
}

// witness: KEY-BROWSER-SHOW-HISTORY
#[test]
fn browser_show_history() {
    witness("KEY-BROWSER-SHOW-HISTORY");
}

// witness: KEY-CHAT-FIND
#[test]
fn chat_find() {
    witness("KEY-CHAT-FIND");
}

// witness: KEY-CHAT-TOGGLE-TERMINAL
#[test]
fn chat_toggle_terminal() {
    witness("KEY-CHAT-TOGGLE-TERMINAL");
}

// witness: KEY-PANES-CLEAR-TITLE
#[test]
fn panes_clear_title() {
    witness("KEY-PANES-CLEAR-TITLE");
}

// witness: KEY-PANES-SET-TITLE
#[test]
fn panes_set_title() {
    witness("KEY-PANES-SET-TITLE");
}

// witness: KEY-PANES-SPLIT-DOWN
#[test]
fn panes_split_down() {
    witness("KEY-PANES-SPLIT-DOWN");
}

// witness: KEY-PANES-SPLIT-RIGHT
#[test]
fn panes_split_right() {
    witness("KEY-PANES-SPLIT-RIGHT");
}

// witness: KEY-TERMINAL-COPY-SESSION-ID
#[test]
fn terminal_copy_session_id() {
    witness("KEY-TERMINAL-COPY-SESSION-ID");
}

// witness: KEY-TERMINAL-PASTE
#[test]
fn terminal_paste() {
    witness("KEY-TERMINAL-PASTE");
}

// witness: KEY-TERMINAL-SELECT-ALL
#[test]
fn terminal_select_all() {
    witness("KEY-TERMINAL-SELECT-ALL");
}

// witness: KEY-SIDEBAR-TOGGLE-SLEEPING
#[test]
fn sidebar_toggle_sleeping() {
    witness("KEY-SIDEBAR-TOGGLE-SLEEPING");
}
