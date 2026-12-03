//! Shared rat-salsa shell for the project tree and repository browser.

pub(crate) use super::tree::tui::ui::image_view;
mod cache_bridge;
mod cache_ui;
mod chrome;
mod clipboard;
pub(crate) mod contrib;
mod contrib_bridge;
mod help_modal;
mod jobs;
mod mouse;
mod omni;
mod persistence;
mod project_picker;
mod published;
mod quick_actions;
pub(crate) mod repos;
mod result_view;
mod runtime_project;
mod search_everywhere;
mod search_providers;
mod search_render;
mod settings_screen;
mod share_modal;
mod shell;
mod shortcut;
mod task_render;
mod task_runner;
mod tg;
pub(crate) mod tui_store;

use std::{path::PathBuf, time::Duration};

use anyhow::Result;
use rat_salsa::{
    Control, RunConfig, SalsaAppContext, SalsaContext,
    poll::{PollCrossterm, PollTimers},
    run_tui,
    timer::{TimeOut, TimerDef},
};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::Event;

use super::tg_i18n::{UiLang, current_lang};
use super::tree::model::PackageTree;
use super::tree::tui::{settings::TreeSettings, state::App as TreeApp, theme::Theme};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Screen {
    Tree,
    Repos,
    Network,
    Contribute,
    Settings,
}

enum PendingAction {
    Copy(PathBuf, Box<repos::cherry_pick::CopyPlan>),
    Cache(PathBuf, cache_bridge::CacheJob),
    Deploy(contrib::deploy::DeployPlan),
    Repo(repos::actions::PendingAction),
    ProfileBatch(Vec<repos::actions::PendingAction>),
    Tg(tg::actions::PendingAction),
}

pub(crate) struct WorkspaceApp {
    pub active: Screen,
    contrib: contrib::ContribState,
    composer: contrib_bridge::Composer,
    layout: Option<tui_store::TuiStoreLayout>,
    from_contrib: bool,
    cache: cache_bridge::CachePanel,
    project_picker: Option<project_picker::ProjectPicker>,
    last_screen: Option<Screen>,
    omni: omni::Navigation,
    pub tree: Option<TreeApp>,
    pub repos: repos::ReposState,
    tg: tg::TgState,
    settings: Option<super::prefs::tui::state::PrefsApp>,
    pub theme: Theme,
    pub lang: UiLang,
    pub flash: Option<crate::commands::tree::tui::ui::Toast>,
    mouse: mouse::MouseState,
    help: help_modal::Help,
    shift: shortcut::DoubleShiftDetector,
    pub quit: bool,
    login: Option<tg::actions::PendingAction>,
    jobs: jobs::Jobs,
    root: PathBuf,
    offline: bool,
    fatal: Option<anyhow::Error>,
}

impl WorkspaceApp {
    fn jump_to_repo(&mut self, repo_name: &str) {
        self.active = Screen::Repos;
        self.repos.select_telegram_repo(repo_name);
    }
    fn new(
        active: Screen,
        tree: Option<PackageTree>,
        root: PathBuf,
        selected: Option<String>,
        offline: bool,
    ) -> Self {
        let settings = TreeSettings::new();
        let theme = settings.theme(&settings.load());
        let tree = tree.map(|tree| {
            let mut app = TreeApp::new(tree);
            app.apply_prefs(TreeSettings::new());
            if !app.rows.is_empty() {
                app.table.select(Some(0));
            }
            app
        });
        let mut repos = repos::ReposState::new(root.clone(), selected, offline);
        repos.set_has_project(tree.is_some());
        if active == Screen::Repos {
            repos.activate();
        }
        let mut tg = tg::TgState::default();
        if active == Screen::Network {
            tg.activate();
        }
        Self {
            active,
            last_screen: None,
            contrib: Default::default(),
            composer: Default::default(),
            layout: None,
            from_contrib: false,
            cache: Default::default(),
            project_picker: None,
            tg,
            settings: None,
            tree,
            repos,
            theme,
            lang: current_lang(),
            omni: Default::default(),
            flash: None,
            mouse: Default::default(),
            help: Default::default(),
            shift: Default::default(),
            quit: false,
            login: None,
            jobs: jobs::Jobs::default(),
            root,
            offline,
            fatal: None,
        }
    }
}

/// Start on a requested screen, detecting a project only in the current directory.
pub(crate) fn run(screen: Screen, selected: Option<String>, offline: bool) -> Result<()> {
    run_with_root(screen, selected, std::env::current_dir()?, offline)
}

pub(crate) fn run_at(screen: Screen, root: PathBuf, offline: bool) -> Result<()> {
    run_with_root(screen, None, root, offline)
}

fn run_with_root(
    screen: Screen,
    selected: Option<String>,
    root: PathBuf,
    offline: bool,
) -> Result<()> {
    let tree = super::resolve_project_root(&root)
        .ok()
        .and_then(|root| super::tree::workspace_tree(&root).ok());
    let active = if screen == Screen::Tree && tree.is_none() {
        Screen::Repos
    } else {
        screen
    };
    let mut app = WorkspaceApp::new(active, tree, root, selected, offline);
    if active == Screen::Settings {
        settings_screen::activate(&mut app)?;
    }
    launch(app)
}

/// Start with the exact tree already resolved by `vibe tree`.
pub(crate) fn run_with_tree(tree: PackageTree, offline: bool) -> Result<()> {
    let root = PathBuf::from(&tree.project.root);
    launch(WorkspaceApp::new(
        Screen::Tree,
        Some(tree),
        root,
        None,
        offline,
    ))
}

#[derive(Debug)]
enum AppEvent {
    Terminal(Event),
    Tick,
}
impl From<Event> for AppEvent {
    fn from(event: Event) -> Self {
        Self::Terminal(event)
    }
}
impl From<TimeOut> for AppEvent {
    fn from(_: TimeOut) -> Self {
        Self::Tick
    }
}
type Global = SalsaAppContext<AppEvent, anyhow::Error>;

fn launch(mut app: WorkspaceApp) -> Result<()> {
    let store = tui_store::TuiStoreLayout::discover();
    app.layout = store.clone();
    if let Some(layout) = &store {
        app.restore_ui(layout);
    }
    if app.active == Screen::Contribute {
        app.activate_contrib();
    }
    app.repos.start_index();
    app.tg.prepare_search();
    loop {
        // Each run owns a new timer context and restores the terminal before returning.
        let mut global = Global::default();
        run_tui(
            init,
            render,
            event,
            error,
            &mut global,
            &mut app,
            RunConfig::default()?
                .poll(PollTimers::new())
                .poll(PollCrossterm),
        )?;
        if let Some(err) = app.fatal.take() {
            return Err(err);
        }
        let Some(login @ tg::actions::PendingAction::Login { .. }) = app.login.take() else {
            break;
        };
        let result = tg::executor::execute(&login, &app.root, app.offline);
        if result.is_err() {
            eprintln!("{}", app.lang.tr("Login failed", "Не удалось войти"));
        }
        if !return_to_browser(app.lang)? {
            break;
        }
        app.repos.invalidate_until_activated();
        app.tg.reload();
        app.active = Screen::Network;
        app.quit = false;
    }
    if let Some(layout) = &store {
        app.save_ui(layout);
    }
    Ok(())
}
/// This pause runs in canonical terminal mode, after any child has exited.
fn return_to_browser(lang: UiLang) -> std::io::Result<bool> {
    use std::io::{IsTerminal, Write};
    let stdin = std::io::stdin();
    if !stdin.is_terminal() {
        return Ok(false);
    }
    eprint!(
        "{}",
        lang.tr(
            "Press Enter to return to Vibe TUI…",
            "Нажмите Enter для возврата в Vibe TUI…"
        )
    );
    std::io::stderr().flush()?;
    let mut line = String::new();
    Ok(stdin.read_line(&mut line)? != 0)
}
fn init(_: &mut WorkspaceApp, ctx: &mut Global) -> Result<()> {
    ctx.add_timer(
        TimerDef::new()
            .timer(Duration::from_millis(100))
            .repeat_forever(),
    );
    Ok(())
}
fn render(area: Rect, buf: &mut Buffer, app: &mut WorkspaceApp, _: &mut Global) -> Result<()> {
    shell::draw(area, buf, app);
    Ok(())
}
fn event(event: &AppEvent, app: &mut WorkspaceApp, _: &mut Global) -> Result<Control<AppEvent>> {
    match event {
        AppEvent::Terminal(event) => {
            if !matches!(event, Event::Mouse(_)) {
                app.mouse.invalidate();
            }
            shell::handle(event, app)
        }
        AppEvent::Tick => {
            let changed = match app.active {
                Screen::Repos => app.repos.poll(),
                Screen::Network => app.tg.poll(),
                _ => false,
            };
            let expired = app.flash.as_ref().is_some_and(|t| t.is_expired());
            if expired {
                app.flash = None;
            }
            let changed = app.poll_cache() | app.poll_composer() | expired | changed;
            let navigation = app.poll_navigation(changed);
            Ok(if app.poll_jobs() || changed || navigation {
                app.mouse.hits.clear();
                Control::Changed
            } else {
                Control::Continue
            })
        }
    }
}
fn error(err: anyhow::Error, app: &mut WorkspaceApp, _: &mut Global) -> Result<Control<AppEvent>> {
    app.fatal = Some(err);
    Ok(Control::Quit)
}

/// Render a workspace after driving the real shell with terminal events.
#[cfg(test)]
fn snapshot_headless(
    app: &mut WorkspaceApp,
    cols: u16,
    rows: u16,
    events: &[Event],
) -> Result<String> {
    for event in events {
        let _ = shell::handle(event, app)?;
    }
    let area = Rect::new(0, 0, cols, rows);
    let mut buf = Buffer::empty(area);
    shell::draw(area, &mut buf, app);
    let mut out = String::new();
    for y in 0..rows {
        for x in 0..cols {
            out.push_str(buf[(x, y)].symbol());
        }
        out.push('\n');
    }
    Ok(out)
}

#[cfg(test)]
mod settings_screen_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tree::model::{Boot, IndexLane, Project, SCHEMA_VERSION};
    use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    mod navigation {
        include!("navigation_tests.rs");
    }

    fn tree() -> PackageTree {
        PackageTree {
            schema_version: SCHEMA_VERSION,
            generated_at: None,
            tool_version: None,
            project: Project {
                root: "/tmp".into(),
                name: None,
                is_workspace: false,
                self_coord: "test/project".into(),
            },
            roots: vec![],
            packages: vec![],
            boot: Boot {
                renamed_anchors: vec![],
                static_lane_name: "STATIC.md".into(),
                static_md: None,
                index_md: IndexLane {
                    present: false,
                    state: crate::commands::tree::model::LaneState::Absent,
                    error: None,
                    path: String::new(),
                    static_pointer: None,
                    entries: vec![],
                },
            },
            in_place_specs: vec![],
            diagnostics: vec![],
        }
    }
    fn key(code: KeyCode) -> Event {
        Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
    }
    fn app(tree: Option<PackageTree>, lang: UiLang) -> WorkspaceApp {
        let mut app = WorkspaceApp::new(
            Screen::Repos,
            tree,
            PathBuf::from("/nonexistent"),
            None,
            true,
        );
        app.lang = lang;
        app
    }
    #[test]
    fn resize_repaints_on_both_screens() -> Result<()> {
        let mut app = app(Some(tree()), UiLang::En);
        assert!(matches!(
            shell::handle(&Event::Resize(80, 24), &mut app)?,
            Control::Changed
        ));
        app.active = Screen::Tree;
        assert!(matches!(
            shell::handle(&Event::Resize(100, 30), &mut app)?,
            Control::Changed
        ));
        Ok(())
    }
    #[test]
    fn disabled_tree_and_notice_are_localized() -> Result<()> {
        for (lang, label, notice) in [
            (UiLang::En, "Project Tree", "No Vibe project"),
            (UiLang::Ru, "Дерево проекта", "В текущей директории"),
        ] {
            let mut app = app(None, lang);
            let text = snapshot_headless(&mut app, 160, 24, &[key(KeyCode::Char('1'))])?;
            assert_eq!(app.active, Screen::Repos);
            assert!(text.contains(label));
            assert!(text.contains(notice));
            let _ = shell::handle(&key(KeyCode::F(4)), &mut app)?;
            assert_eq!(app.active, Screen::Network);
            let _ = shell::handle(&key(KeyCode::F(4)), &mut app)?;
            assert_eq!(app.active, Screen::Contribute);
            let _ = shell::handle(&key(KeyCode::F(4)), &mut app)?;
            assert_eq!(app.active, Screen::Settings);
            let _ = shell::handle(&key(KeyCode::F(4)), &mut app)?;
            assert_eq!(app.active, Screen::Repos);
        }
        Ok(())
    }
    #[test]
    fn settings_switches_and_propagates_language_and_theme() -> Result<()> {
        let mut app = app(Some(tree()), UiLang::En);
        let _ = shell::handle(&key(KeyCode::F(9)), &mut app)?;
        assert_eq!(app.active, Screen::Settings);
        let tmp = tempfile::tempdir()?;
        let settings = app.settings.as_mut().unwrap();
        settings.bind_paths(
            tmp.path().join("user.toml"),
            tmp.path().join("settings.toml"),
            tmp.path().join("settings.local.toml"),
        );
        settings.open_page_focused("vibe.prefs.appearance.language", "vibe.ui.language");
        let _ = shell::handle(&key(KeyCode::Right), &mut app)?;
        assert_eq!(app.lang, UiLang::Ru);
        let screen = snapshot_headless(&mut app, 160, 30, &[])?;
        assert!(
            screen.contains("Палитра") && screen.contains("Страницы") && screen.contains("Язык")
        );
        let ctrl_s = Event::Key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
        let _ = shell::handle(&ctrl_s, &mut app)?;
        app.settings
            .as_mut()
            .unwrap()
            .open_page_focused("vibe.prefs.appearance.palette", "vibe.tree.palette");
        let _ = shell::handle(&key(KeyCode::Right), &mut app)?;
        assert_eq!(app.theme.palette_name(), "catppuccin-mocha");
        let _ = shell::handle(&ctrl_s, &mut app)?;
        let _ = shell::handle(&key(KeyCode::Char('2')), &mut app)?;
        assert_eq!(app.active, Screen::Repos);
        assert_eq!(
            app.theme.palette_name(),
            app.tree
                .as_ref()
                .map(|t| t.theme.palette_name())
                .unwrap_or("")
        );
        assert!(snapshot_headless(&mut app, 160, 24, &[])?.contains("Настройки"));
        Ok(())
    }
    #[test]
    fn available_tree_switches_and_search_captures_digits() -> Result<()> {
        for lang in [UiLang::En, UiLang::Ru] {
            let mut app = app(Some(tree()), lang);
            let _ = shell::handle(&key(KeyCode::Char('1')), &mut app)?;
            assert_eq!(app.active, Screen::Tree);
            let _ = shell::handle(&key(KeyCode::F(4)), &mut app)?;
            assert_eq!(app.active, Screen::Repos);
            let _ = shell::handle(&key(KeyCode::Char('/')), &mut app)?;
            assert!(app.repos.captures_keys());
            let _ = shell::handle(&key(KeyCode::Char('1')), &mut app)?;
            assert_eq!(app.active, Screen::Repos);
            let _ = shell::handle(&key(KeyCode::Esc), &mut app)?;
            let _ = shell::handle(&key(KeyCode::Char('1')), &mut app)?;
            assert_eq!(app.active, Screen::Tree);
            let _ = shell::handle(&key(KeyCode::Char('2')), &mut app)?;
            assert_eq!(app.active, Screen::Repos);
        }
        Ok(())
    }
}
