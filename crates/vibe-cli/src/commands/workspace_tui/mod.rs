#![deny(unsafe_code)]
//! Shared shell for the project tree and repository browser.
pub(crate) use super::tree::tui::ui::image_view;
pub(crate) mod actions_catalog;
mod agents_bridge;
mod agents_browser;
mod agents_host;
pub(crate) mod agents_inbox;
pub(crate) mod agents_nav;
mod agents_pocket;
pub(crate) mod agents_pult;
pub(crate) mod agents_search;
pub(crate) mod agents_stage;
pub(crate) mod branch_tree;
mod branches;
mod cache_bridge;
mod cache_ui;
mod changes;
mod chrome;
pub(crate) mod clipboard;
pub(crate) mod commit;
pub(crate) mod compare_ui;
pub(crate) mod contrib;
mod contrib_bridge;
mod header_coords;
mod help_modal;
mod jobs;
mod keyboard_modal;
#[cfg(test)]
mod latency_gate;
mod local_history_sink;
pub(crate) mod log;
mod media_card;
mod mouse;
mod omni;
mod persistence;
mod project_picker;
mod published;
mod quick_actions;
pub(crate) mod repos;
mod result_view;
mod return_stack;
mod runtime_project;
mod search_clip;
mod search_everywhere;
mod search_fts;
#[cfg(test)]
mod search_fts_tests;
mod search_log;
mod search_providers;
mod search_render;
mod search_worktrees;
mod settings_screen;
mod share_modal;
mod shell;
mod shell_dispatch;
mod shortcut;
mod shortcuts_view;
pub(crate) mod slot_engine;
mod source_editor;
mod source_editor_syntax;
mod subshell;
mod subtree_modal;
mod task_render;
mod task_runner;
#[cfg(test)]
mod tests_cross_nav;
pub(crate) mod text_search;
mod tg;
pub(crate) mod tui_store;
use super::tg_i18n::{UiLang, current_lang};
use super::tree::model::PackageTree;
use super::tree::tui::{settings::TreeSettings, state::App as TreeApp, theme::Theme};
use super::tree::tui::{
    settings::ui_prefs::{EditorPrefs, read_editor_prefs},
    ui::editor::{
        EditLocationStack, EditorPosition, HistorySink, NavigationStack, NoopHistorySink,
    },
};
use anyhow::Result;
use rat_salsa::Control;
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::Event;
use std::{path::PathBuf, sync::Arc, time::Duration};
mod dir_prober;
mod editor_bridge;
mod event_loop;
#[cfg(test)]
mod event_loop_tests;
mod file_edit_prompt;
mod file_edit_session;
mod file_manager;
mod files_bridge;
mod foreground;
use file_edit_session::SessionEditor::Source;
use file_manager::{FileManagerMode, FileManagerWidget};
mod navigation;
mod projects;
mod screens;
mod worktree_identity;
mod worktree_selector;
mod worktrees;
use super::tree::tui::settings::ui_prefs::{WorktreePrefs, read_ui_prefs};
use foreground::ForegroundRequest;
pub(crate) use screens::{LaunchEntry, NavIntent, Screen, ShellMode};
pub(crate) use worktree_selector::{Purpose, SelectorChoice, run_worktree_selector};
enum PendingAction {
    Worktree(Box<worktrees::WorktreeJobRequest>),
    Copy(PathBuf, Box<repos::cherry_pick::CopyPlan>),
    Cache(PathBuf, cache_bridge::CacheJob),
    Deploy(contrib::deploy::DeployPlan),
    Repo(repos::actions::PendingAction),
    ProfileBatch(Vec<repos::actions::PendingAction>),
    Tg(tg::actions::PendingAction),
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum TreeOrigin {
    Contribute,
    Worktrees { common_dir: PathBuf, path: PathBuf },
}
pub(crate) struct WorkspaceApp {
    purpose: Purpose,
    pub active: Screen,
    projects: projects::Projects,
    roster: agents_bridge::Roster,
    pub(super) user_keymap: actions_catalog::user_keymap::UserKeymapState,
    pub(crate) actions: actions_catalog::WorkspaceActionBundle,
    pub(super) log: log::LogScreenState,
    commit: commit::CommitScreenState,
    contrib: contrib::ContribState,
    composer: contrib_bridge::Composer,
    layout: Option<tui_store::TuiStoreLayout>,
    tree_origin: Option<TreeOrigin>,
    pub(super) return_stack: return_stack::NavReturnStack,
    checkouts: search_worktrees::CheckoutIndex,
    header_coords: header_coords::HeaderCoordsCache,
    keyboard_prefs: super::tree::tui::settings::ui_prefs::KeyboardPrefs,
    layout_map: super::tree::tui::settings::keyboard_layout::EffectiveLayoutMap,
    keyboard_modal: Option<keyboard_modal::KeyboardModal>,
    physical_supported: bool,
    pub(crate) ctrl_enter_confirmed: bool,
    pub(crate) ctrl_shift_k_confirmed: bool,
    keyboard_hint_shown: bool,
    inventory_gen: u64,
    search_fts: search_fts::Provider,
    cache: cache_bridge::CachePanel,
    project_picker: Option<project_picker::ProjectPicker>,
    last_screen: Option<Screen>,
    omni: omni::Navigation,
    pub tree: Option<TreeApp>,
    pub repos: repos::ReposState,
    tg: tg::TgState,
    settings: Option<super::prefs::tui::state::PrefsApp>,
    pub theme: Theme,
    view_prefs: shell::ViewPrefs,
    pub lang: UiLang,
    pub flash: Option<crate::commands::tree::tui::ui::Toast>,
    mouse: mouse::MouseState,
    help: help_modal::Help,
    shift: shortcut::DoubleShiftDetector,
    pub quit: bool,
    external_error: Option<foreground::external_diff::ErrorModal>,
    foreground: Option<ForegroundRequest>,
    mode: ShellMode,
    editor_prefs: EditorPrefs,
    editor_nav: NavigationStack,
    edit_locations: EditLocationStack,
    history_sink: Arc<dyn HistorySink>,
    blame: file_edit_session::blame_view::Controller,
    media: Option<media_card::Card>,
    file_edit: Option<file_edit_session::FileEditSession>,
    files: FileManagerWidget,
    embedded_files: FileManagerWidget,
    worktrees: worktrees::Worktrees,
    pub(super) branches: branches::BranchesState,
    prober: dir_prober::AsyncDirProber,
    dir_cache: tui_store::dir_meta_cache::DirMetaCache,
    workspace_worker: Option<tui_store::workspace_worker::WorkspaceWorker>,
    worktree_prefs: WorktreePrefs,
    color_policy: super::tree::tui::theme::worktree_color::WorktreeColorPolicy,
    jobs: jobs::Jobs,
    root: PathBuf,
    offline: bool,
    #[cfg(test)]
    last_draw_skipped_background: bool,
    fatal: Option<anyhow::Error>,
}
fn markdown(path: &std::path::Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
}
impl WorkspaceApp {
    #[cfg(test)]
    fn last_draw_skipped_background(&self) -> bool {
        self.last_draw_skipped_background
    }
    fn open_editor(
        &mut self,
        origin: files_bridge::Origin,
        path: PathBuf,
        line: Option<usize>,
    ) -> Control<AppEvent> {
        self.open_at(
            origin,
            path,
            line.map(|n| EditorPosition {
                line: n.saturating_sub(1),
                scroll_top: n.saturating_sub(1),
                ..Default::default()
            }),
        )
    }
    fn open_at(
        &mut self,
        origin: files_bridge::Origin,
        path: PathBuf,
        pos: Option<EditorPosition>,
    ) -> Control<AppEvent> {
        let md = markdown(&path);
        let widget = match origin {
            files_bridge::Origin::Files => &self.files,
            files_bridge::Origin::Embedded => &self.embedded_files,
        };
        if self.editor_prefs.prefer_external || md && widget.prefer_external_md() {
            return self.request_foreground(match pos {
                Some(p) => ForegroundRequest::EditorAt(path, p.line.saturating_add(1)),
                None => ForegroundRequest::Editor(path),
            });
        }
        self.install_editor(origin, path, pos, md, true);
        Control::Changed
    }
    pub(crate) fn commit_submit_key_label(&self) -> &'static str {
        if self.ctrl_enter_confirmed {
            "Ctrl+Enter"
        } else {
            "Ctrl+S"
        }
    }
    pub(crate) fn active_files_cwd(&self) -> PathBuf {
        if self.embedded_focused() {
            self.embedded_files.active_root()
        } else {
            self.files.active_root()
        }
        .to_owned()
    }
    fn jump_to_repo(&mut self, repo_name: &str) {
        if !self.navigate(Screen::Repos, NavIntent::Plain) {
            return;
        }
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
        let prefs = settings.load();
        let (_, worktree_prefs) = read_ui_prefs(&prefs);
        let keyboard_prefs = super::tree::tui::settings::ui_prefs::read_keyboard_prefs(&prefs);
        let layout_map = super::tree::tui::settings::keyboard_layout::EffectiveLayoutMap::from_ids(
            &keyboard_prefs.layouts,
            keyboard_prefs.custom_shift_digits,
        );
        let theme = settings.theme(&prefs);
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
        let actions = actions_catalog::WorkspaceActionBundle::build();
        let mut app = Self {
            purpose: Purpose::Browse,
            user_keymap: actions_catalog::user_keymap::UserKeymapState::load(&actions),
            actions,
            commit: Default::default(),
            log: Default::default(),
            active,
            last_screen: None,
            contrib: Default::default(),
            composer: Default::default(),
            layout: None,
            tree_origin: None,
            return_stack: Default::default(),
            checkouts: Default::default(),
            header_coords: Default::default(),
            keyboard_prefs,
            layout_map,
            keyboard_modal: None,
            physical_supported: false,
            ctrl_enter_confirmed: false,
            ctrl_shift_k_confirmed: false,
            keyboard_hint_shown: false,
            inventory_gen: 0,
            search_fts: Default::default(),
            cache: Default::default(),
            project_picker: None,
            tg,
            settings: None,
            tree,
            repos,
            theme,
            view_prefs: shell::ViewPrefs::read(&prefs),
            lang: super::tree::tui::settings::ui_prefs::env_ui_lang().unwrap_or_else(current_lang),
            projects: Default::default(),
            roster: Default::default(),
            omni: Default::default(),
            flash: None,
            mouse: Default::default(),
            help: Default::default(),
            shift: Default::default(),
            quit: false,
            external_error: None,
            foreground: None,
            blame: Default::default(),
            media: None,
            file_edit: None,
            editor_prefs: read_editor_prefs(&prefs),
            editor_nav: NavigationStack::new(64),
            edit_locations: EditLocationStack::default(),
            history_sink: Arc::new(NoopHistorySink),
            mode: ShellMode::Full,
            files: FileManagerWidget::new(FileManagerMode::DualPane, root.clone(), None),
            embedded_files: FileManagerWidget::new(FileManagerMode::SinglePane, root.clone(), None)
                .with_probe_owner(dir_prober::ProbeOwner::EmbeddedLeft, None),
            worktrees: Default::default(),
            branches: branches::BranchesState::new(root.clone()),
            prober: Default::default(),
            dir_cache: Default::default(),
            workspace_worker: None,
            worktree_prefs,
            color_policy: worktree_prefs.into(),
            jobs: jobs::Jobs::default(),
            root,
            offline,
            #[cfg(test)]
            last_draw_skipped_background: false,
            fatal: None,
        };
        app.view_prefs
            .apply(&mut app.files, &mut app.embedded_files, &app.root);
        app.files.configure_preview(&prefs);
        app.embedded_files.configure_preview(&prefs);
        app.commit.diff_prefs = super::tree::tui::settings::ui_prefs::read_diff_prefs(&prefs);
        app.set_history_sink(app.history_sink.clone());
        if let Err(e) = search_providers::prepare_settings(&mut app) {
            app.worktree_notice(&format!("Settings search unavailable: {e}"));
        }
        if active == Screen::Log {
            app.log.activate(app.root.clone());
        }
        if active == Screen::Commit {
            app.commit.activate(app.root.clone());
        }
        actions_catalog::sync::sync_all_screen_keymaps(&mut app);
        app.refresh_header_coords();
        app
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
    run_with_entry(LaunchEntry {
        screen,
        mode: ShellMode::Full,
        root,
        selected,
        offline,
        intent: NavIntent::Plain,
    })
}
pub(super) fn run_files(output: Option<PathBuf>, entry: LaunchEntry) -> Result<()> {
    if let (Some(path), Some(SelectorChoice::Existing(dir))) =
        (output, run_for_purpose(entry, Purpose::Browse)?)
    {
        file_edit_session::write_printwd_file(&path, &dir)?;
    }
    Ok(())
}
pub(crate) fn run_with_entry(entry: LaunchEntry) -> Result<()> {
    run_for_purpose(entry, Purpose::Browse).map(drop)
}
fn run_for_purpose(entry: LaunchEntry, purpose: Purpose) -> Result<Option<SelectorChoice>> {
    let LaunchEntry {
        screen,
        mode,
        root,
        selected,
        offline,
        intent,
    } = entry;
    let tree = super::resolve_project_root(&root)
        .ok()
        .and_then(|root| super::tree::workspace_tree(&root).ok());
    let active = if screen == Screen::Tree && tree.is_none() {
        Screen::Repos
    } else {
        screen
    };
    let mut app = WorkspaceApp::new(active, tree, root, selected, offline);
    app.purpose = purpose;
    if active == Screen::Worktrees && matches!(intent, NavIntent::Plain) {
        app.refresh_worktrees(None);
    } else if !matches!(intent, NavIntent::Plain) || active == Screen::Settings {
        anyhow::ensure!(app.navigate(active, intent), "unable to open launch target");
    }
    app.mode = mode;
    launch(app)
}

/// Start with the exact tree already resolved by `vibe tree`.
pub(crate) fn run_with_tree(tree: PackageTree, offline: bool, mode: ShellMode) -> Result<()> {
    let root = PathBuf::from(&tree.project.root);
    let mut app = WorkspaceApp::new(Screen::Tree, Some(tree), root, None, offline);
    app.mode = mode;
    launch(app).map(drop)
}

#[derive(Debug)]
enum AppEvent {
    Terminal(Event),
}
impl From<Event> for AppEvent {
    fn from(event: Event) -> Self {
        Self::Terminal(event)
    }
}

fn launch(mut app: WorkspaceApp) -> Result<Option<SelectorChoice>> {
    app.set_history_sink(Arc::new(local_history_sink::LocalHistorySink::new()));
    let store = tui_store::TuiStoreLayout::discover();
    app.layout = store.clone();
    app.search_fts.worker = search_fts::Worker::start(
        store
            .as_ref()
            .map(|layout| tui_store::workspace_db::workspace_db_path(&layout.root())),
    );
    if let Some(layout) = &store {
        if !app.is_selector() {
            app.restore_ui(layout);
        }
        app.workspace_worker = tui_store::workspace_worker::WorkspaceWorker::start(layout.root());
        app.update_checkout_index();
    }
    if app.roster.pult.stage.attach_id.is_some() {
        app.active = Screen::Agents;
        app.roster.inbox_active = false;
    }
    let result = run_terminal(&mut app, store.as_ref());
    if let Some(worker) = app.workspace_worker.take() {
        worker.shutdown_bounded(Duration::from_millis(250));
    }
    result
}
pub(crate) fn take_selector_choice(app: &mut WorkspaceApp) -> Option<SelectorChoice> {
    if let Purpose::SelectWorktree { selected, .. } = &mut app.purpose {
        app.worktrees
            .selector_create
            .take()
            .or_else(|| selected.take().map(SelectorChoice::Existing))
    } else {
        None
    }
}
fn run_terminal(
    app: &mut WorkspaceApp,
    store: Option<&tui_store::TuiStoreLayout>,
) -> Result<Option<SelectorChoice>> {
    if app.active != Screen::Worktrees {
        app.refresh_worktrees(None);
    }
    app.repos.start_index();
    search_providers::prepare(app)?;
    loop {
        event_loop::run_session(app)?;
        if let Some(err) = app.fatal.take() {
            return Err(err);
        }
        if matches!(app.purpose, Purpose::SelectWorktree { .. }) {
            return Ok(take_selector_choice(app));
        }
        let Some(request) = app.foreground.take() else {
            break;
        };
        let login = matches!(&request, ForegroundRequest::Login(_));
        if let Err(e) = request.run(app) {
            eprintln!("{e:#}");
        }
        app.invalidate_foreground_probes();
        if login && !return_to_browser(app.lang)? {
            break;
        }
        app.repos.invalidate_until_activated();
        app.tg.reload();
        if app.active == Screen::Worktrees {
            app.refresh_worktrees(None);
        }
        app.quit = false;
    }
    if let Some(layout) = store {
        app.save_ui(layout);
    }
    Ok(Some(SelectorChoice::Existing(app.active_files_cwd())))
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
#[path = "shell_tests.rs"]
mod tests;
#[cfg(test)]
mod tests_header_and_shell;
#[cfg(test)]
mod tests_return_stack;
#[cfg(test)]
mod ui_architecture_tests;
#[cfg(test)]
#[path = "w1c_syntax_session_tests.rs"]
mod w1c_syntax_session_tests;
#[cfg(test)]
#[path = "w6_premerge_tests.rs"]
mod w6_premerge_tests;

pub(crate) fn attach_terminal(id: String) -> Result<()> {
    let mut app = WorkspaceApp::new(Screen::Agents, None, std::env::current_dir()?, None, false);
    app.roster.pult.stage.attach_id = Some(id);
    launch(app).map(|_| ())
}

#[cfg(test)]
mod prefs_effects_tests;
