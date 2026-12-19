#![deny(unsafe_code)]
//! Selection is a purpose, independent of the current screen or its chrome.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::*;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use search_everywhere::Action;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SelectorChoice {
    Existing(PathBuf),
    CreateAuto,
    CreateNamed(String),
}

#[derive(Default)]
pub(crate) enum Purpose {
    #[default]
    Browse,
    SelectWorktree {
        originating_common: PathBuf,
        selected: Option<PathBuf>,
    },
}

pub(crate) fn run_worktree_selector(
    root: PathBuf,
    mode: ShellMode,
    originating_common: PathBuf,
    offline: bool,
) -> Result<Option<SelectorChoice>> {
    let entry = LaunchEntry {
        screen: Screen::Worktrees,
        mode,
        root: root.clone(),
        selected: None,
        offline,
        intent: NavIntent::FocusWorktree {
            common_dir: originating_common.clone(),
            path: root,
        },
    };
    super::run_for_purpose(
        entry,
        Purpose::SelectWorktree {
            originating_common,
            selected: None,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tree::tui::{
        settings::ui_prefs::WorktreeViewMode, ui::hit_map::HitTarget,
    };
    use ratatui_crossterm::crossterm::event::{
        KeyEventKind, MouseButton, MouseEvent, MouseEventKind,
    };
    fn selector(root: &std::path::Path) -> WorkspaceApp {
        let mut app = WorkspaceApp::new(Screen::Worktrees, None, root.into(), None, true);
        app.purpose = Purpose::SelectWorktree {
            originating_common: root.join(".git"),
            selected: None,
        };
        app
    }
    fn key(app: &mut WorkspaceApp, code: KeyCode) -> Result<Control<AppEvent>> {
        shell::handle(&Event::Key(KeyEvent::new(code, KeyModifiers::NONE)), app)
    }
    #[test]
    fn wtw5_selector_n_prompts_and_returns_create_choice() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        use super::super::take_selector_choice;
        use crate::commands::tree::tui::theme::{PaletteName, Tier};
        let _child = tempfile::Builder::new()
            .prefix("child")
            .rand_bytes(0)
            .tempdir_in(root)?;
        let mut app = selector(root);
        app.worktrees.wtw5_seed_family(root)?;
        app.worktree_prefs.family_mode = true;
        app.worktree_prefs.default_view = WorktreeViewMode::Treemap;
        for c in ['n', 'т'] {
            if c == 'т' {
                app.theme = Theme::new(PaletteName::MisanthropicDark, Tier::T0);
            }
            assert!(matches!(key(&mut app, KeyCode::Char(c))?, Control::Changed));
            assert!(app.flash.is_none());
            assert!(app.foreground.is_none() && !app.jobs_open());
            assert!(app.worktrees.selector_prompt.is_some());
            let snap = snapshot_headless(&mut app, 120, 30, &[])?;
            assert!(snap.contains("New worktree for agent"));
            if c == 'т' {
                assert!(snap.contains("+ New worktree for agent ==="));
            }
            assert!(matches!(key(&mut app, KeyCode::Esc)?, Control::Changed));
            assert!(app.worktrees.selector_prompt.is_none());
            assert_eq!(take_selector_choice(&mut app), None);
            assert_eq!(std::fs::read_dir(root)?.count(), 1);
        }
        let _ = key(&mut app, KeyCode::Char('n'))?;
        assert!(matches!(key(&mut app, KeyCode::Enter)?, Control::Quit));
        assert_eq!(
            take_selector_choice(&mut app),
            Some(SelectorChoice::CreateAuto)
        );
        let _ = key(&mut app, KeyCode::Char('n'))?;
        for c in "bad..name".chars() {
            let _ = key(&mut app, KeyCode::Char(c))?;
        }
        assert!(matches!(key(&mut app, KeyCode::Enter)?, Control::Changed));
        assert!(matches!(app.worktrees.selector_prompt, Some((_, Some(_)))));
        assert_eq!(take_selector_choice(&mut app), None);
        for _ in "bad..name".chars() {
            let _ = key(&mut app, KeyCode::Backspace)?;
        }
        let _ = shell::handle(&Event::Paste(" feat/agent-ui\n ".into()), &mut app)?;
        assert!(matches!(key(&mut app, KeyCode::Enter)?, Control::Quit));
        assert_eq!(
            take_selector_choice(&mut app),
            Some(SelectorChoice::CreateNamed("feat/agent-ui".into()))
        );
        assert!(app.foreground.is_none() && !app.jobs_open());
        assert_eq!(std::fs::read_dir(root)?.count(), 1);
        assert!(matches!(key(&mut app, KeyCode::Enter)?, Control::Quit));
        assert_eq!(
            take_selector_choice(&mut app),
            Some(SelectorChoice::Existing(root.to_path_buf()))
        );
        Ok(())
    }
    #[test]
    fn wtw5_dispatch_refuses_side_effects() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        let mut app = selector(root);
        app.worktrees.seed_test_checkout(root.into());
        let gc = repos::actions::ActionKind::Gc.pending(Default::default(), Default::default());
        let _ = app.submit(PendingAction::Repo(gc));
        assert!(!app.jobs_open());
        for req in [
            ForegroundRequest::Editor(root.into()),
            ForegroundRequest::Agent(root.into()),
            ForegroundRequest::Login(tg::actions::PendingAction::Login {
                phone: false,
                alias: String::new(),
                storage: "auto".into(),
            }),
        ] {
            assert!(matches!(app.request_foreground(req), Control::Changed));
            assert!(app.foreground.is_none());
        }
        for cmd in ['m', 'd', 'a'] {
            app.flash = None;
            let _ = key(&mut app, KeyCode::Char(cmd))?;
            assert!(app.flash.is_some() && app.foreground.is_none());
        }
        app.flash = None;
        let _ = key(&mut app, KeyCode::Char('n'))?;
        assert!(
            app.flash.is_none()
                && app.foreground.is_none()
                && !app.jobs_open()
                && app.worktrees.selector_prompt.is_some()
        );
        let _ = key(&mut app, KeyCode::Esc)?;
        assert!(app.worktrees.selector_prompt.is_none());
        for action in [
            Action::WorktreeNewChild,
            Action::Login,
            Action::Publish,
            Action::Language,
        ] {
            assert!(
                !quick_actions::items(&app).iter().any(
                    |i| matches!(&i.target,search_everywhere::Target::Action(a) if *a==action)
                )
            );
            app.flash = None;
            let _ = quick_actions::run(&mut app, action)?;
            assert!(app.flash.is_some());
        }
        app.mouse.hits.push(
            Rect::new(0, 0, 1, 1),
            HitTarget::WriteGate {
                prompt: 1,
                approve: true,
            },
        );
        app.flash = None;
        let _ = shell::handle(
            &Event::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: 0,
                row: 0,
                modifiers: KeyModifiers::NONE,
            }),
            &mut app,
        )?;
        assert!(app.flash.is_some() && !app.jobs_open());
        for embedded in [false, true] {
            app.flash = None;
            app.wtw3_request_mkdir(embedded, root.into());
            assert!(app.flash.is_some() && !root.join("probe-dir").exists());
        }
        let original = app.worktree_prefs;
        for c in ['v', 'c', 'h', 'z', 'w', ']', '['] {
            let before = app.worktree_prefs;
            let _ = key(&mut app, KeyCode::Char(c))?;
            assert_ne!(before, app.worktree_prefs);
        }
        assert_ne!(original, app.worktree_prefs);
        app.active = Screen::Settings;
        app.flash = None;
        let _ = settings_screen::handle(
            &Event::Key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL)),
            &mut app,
        )?;
        assert!(app.flash.is_some());
        Ok(())
    }
    #[test]
    fn wtw5_selection_navigation_and_cancel() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        let _child = tempfile::Builder::new()
            .prefix("child")
            .rand_bytes(0)
            .tempdir_in(root)?;
        let mut app = selector(root);
        app.lang = UiLang::En;
        app.worktrees.wtw5_seed_family(root)?;
        app.worktree_prefs.family_mode = true;
        app.worktree_prefs.default_view = WorktreeViewMode::Treemap;
        for mode in [ShellMode::Full, ShellMode::FullScreen] {
            app.mode = mode;
            let snap = snapshot_headless(&mut app, 120, 30, &[])?;
            assert!(snap.matches("Select for agent").count() == 2);
        }
        let _ = key(&mut app, KeyCode::Right)?;
        snapshot_headless(&mut app, 120, 30, &[])?;
        let _ = key(&mut app, KeyCode::Backspace)?;
        assert!(matches!(key(&mut app, KeyCode::Enter)?, Control::Quit));
        assert!(matches!(&app.purpose,Purpose::SelectWorktree{selected:Some(p),..} if p==root));
        snapshot_headless(&mut app, 120, 30, &[])?;
        let _ = key(&mut app, KeyCode::Char('l'))?;
        assert!(matches!(key(&mut app, KeyCode::Enter)?, Control::Quit));
        assert!(
            matches!(&app.purpose,Purpose::SelectWorktree{selected:Some(p),..} if *p==root.join("child"))
        );
        app.purpose = Purpose::SelectWorktree {
            originating_common: root.join("foreign"),
            selected: None,
        };
        assert!(matches!(key(&mut app, KeyCode::Enter)?, Control::Changed));
        assert!(app.flash.is_some());
        for kind in [KeyEventKind::Release, KeyEventKind::Repeat] {
            assert!(!matches!(
                shell::handle(
                    &Event::Key(KeyEvent {
                        kind,
                        ..KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)
                    }),
                    &mut app
                )?,
                Control::Quit
            ));
        }
        for screen in Screen::ORDER {
            app.active = screen;
            for code in [KeyCode::Char('q'), KeyCode::Esc] {
                assert!(matches!(key(&mut app, code)?, Control::Quit));
                assert!(matches!(
                    app.purpose,
                    Purpose::SelectWorktree { selected: None, .. }
                ));
            }
        }
        app.active = Screen::Worktrees;
        let _ = key(&mut app, KeyCode::F(1))?;
        assert!(app.navigation_open());
        assert!(matches!(key(&mut app, KeyCode::Esc)?, Control::Changed));
        assert!(!app.navigation_open());
        Ok(())
    }
}

impl WorkspaceApp {
    pub(super) fn is_selector(&self) -> bool {
        matches!(self.purpose, Purpose::SelectWorktree { .. })
    }
    pub(super) fn inspection_only(&mut self) -> Control<AppEvent> {
        self.worktree_notice(self.lang.tr(
            "Selection mode: inspection only",
            "Режим выбора: только просмотр",
        ));
        Control::Changed
    }
    pub(super) fn allow_action(&self, action: &Action) -> bool {
        !self.is_selector()
            || matches!(
                action,
                Action::ToggleShellMode
                    | Action::TerminalKeyProbe
                    | Action::SlotOpenDual
                    | Action::SlotMoreColumns
                    | Action::SlotFewerColumns
                    | Action::SlotVirtualPlaces
                    | Action::Open(_)
                    | Action::SetWorktreeView(_)
                    | Action::ToggleWorktreeColor
                    | Action::ToggleWorktreeTreemapMetric
                    | Action::ToggleWorktreeFamily
            )
    }
    // Other tabs have their own commands that can write without submitting a job.
    // Admit only inspection gestures, not arbitrary input into those controllers.
    pub(super) fn allow_tab_key(&self, key: KeyEvent) -> bool {
        !self.is_selector()
            || (self.active == Screen::Settings
                && key.modifiers.is_empty()
                && key.code == KeyCode::Char('t'))
            || matches!(self.active, Screen::Worktrees | Screen::Files)
            || (key.modifiers == KeyModifiers::NONE
                && matches!(
                    key.code,
                    KeyCode::Up
                        | KeyCode::Down
                        | KeyCode::PageUp
                        | KeyCode::PageDown
                        | KeyCode::Home
                        | KeyCode::End
                ))
    }
    pub(super) fn request_foreground(&mut self, req: ForegroundRequest) -> Control<AppEvent> {
        if self.is_selector() {
            return self.inspection_only();
        }
        self.foreground = Some(req);
        Control::Quit
    }
    pub(super) fn selector_frame(&self, area: Rect, buf: &mut Buffer) -> Rect {
        if !self.is_selector() || area.is_empty() {
            return area;
        }
        let caption = self.lang.tr(
            "Select for agent · Enter choose · n new · Esc cancel",
            "Выбор для агента · Enter выбрать · n новое · Esc отмена",
        );
        for y in [area.y, area.bottom() - 1] {
            buf.set_stringn(area.x, y, caption, area.width.into(), self.theme.title());
        }
        Rect::new(
            area.x,
            area.y + 1,
            area.width,
            area.height.saturating_sub(2),
        )
    }
}
