specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::{file_manager::FileManagerAction as A, *};
#[derive(Clone, Copy)]
enum Origin {
    Files,
    Embedded,
}
impl WorkspaceApp {
    pub(super) fn invalidate_foreground_probes(&mut self) {
        self.prober.invalidate();
        self.files.refresh();
        self.embedded_files.refresh();
    }
    pub(super) fn file_input(&mut self, event: &Event) -> Control<AppEvent> {
        let action = self.files.handle(event, &mut self.dir_cache);
        self.dispatch_file_action(Origin::Files, action)
    }
    pub(super) fn embedded_input(&mut self, event: &Event) -> Control<AppEvent> {
        let action = self.embedded_files.handle(event, &mut self.dir_cache);
        self.dispatch_file_action(Origin::Embedded, action)
    }
    fn dispatch_file_action(&mut self, origin: Origin, action: Option<A>) -> Control<AppEvent> {
        if self.is_selector() && matches!(action, Some(A::RequestFsOp(_))) {
            return self.inspection_only();
        }
        let lifecycle_busy = self.worktree_job_running();
        let widget = match origin {
            Origin::Files => &mut self.files,
            Origin::Embedded => &mut self.embedded_files,
        };
        match action {
            Some(A::OpenSearchEverywhere) => {
                use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
                let _ = self.navigation_event(
                    &Event::Key(KeyEvent::new(KeyCode::F(1), KeyModifiers::NONE)),
                    false,
                );
            }
            Some(A::Quit) if matches!(origin, Origin::Embedded) => self.set_embedded_focus(false),
            Some(A::Quit) => return Control::Quit,
            Some(A::OpenProjectInTree(p)) => {
                self.navigate(Screen::Tree, NavIntent::OpenProject(p));
            }
            Some(A::OpenInDualFiles(p)) => {
                self.navigate(
                    Screen::Files,
                    NavIntent::OpenFiles {
                        left: p,
                        right: None,
                    },
                );
            }
            Some(A::JumpToWorktree(common_dir, path)) => {
                self.navigate(
                    Screen::Worktrees,
                    NavIntent::FocusWorktree { common_dir, path },
                );
            }
            Some(A::LaunchAgentHere(p)) => {
                return self.request_foreground(ForegroundRequest::Agent(p));
            }
            Some(A::RunExternalEditor(p)) => {
                return self.request_foreground(ForegroundRequest::Editor(p));
            }
            Some(A::Notify(s)) => widget.status = s,
            Some(A::RequestFsOp(_)) if lifecycle_busy => {
                widget.status = "Worktree operation in progress; Files operation refused".into()
            }
            Some(A::RequestFsOp(op)) => widget.execute(op, self.root.clone()),
            None => {}
        }
        Control::Changed
    }
}

#[cfg(test)]
#[test]
fn vfs4_worktrees_bridge_files_links_and_foreground_editor_agent_handoff_invalidate_probes()
-> Result<()> {
    use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers};
    let dir = tempfile::tempdir()?;
    let root = dir.path().to_path_buf();
    let path = root.join("test.txt");
    std::fs::write(&path, b"data")?;
    let mut app = WorkspaceApp::new(Screen::Worktrees, None, root.clone(), None, true);
    app.worktrees.seed_test_checkout(root.clone());
    let key = |code| Event::Key(KeyEvent::new(code, KeyModifiers::NONE));
    assert!(matches!(
        shell::handle(&key(K::Char('f')), &mut app)?,
        Control::Changed
    ));
    assert_eq!(app.active, Screen::Files);
    let load = |app: &mut WorkspaceApp| {
        app.files.visible_probe_requests(&mut app.prober);
        app.files.apply_probe_updates(
            dir_prober::ProbeOwner::FilesLeft,
            dir_prober::Update::Files(vec![(path.clone(), false)], false),
        );
    };
    load(&mut app);
    assert!(matches!(
        shell::handle(&key(K::F(4)), &mut app)?,
        Control::Quit
    ));
    assert_eq!(app.active, Screen::Files);
    assert!(matches!(app.foreground.take(),Some(ForegroundRequest::Editor(p)) if p==path));
    app.invalidate_foreground_probes();
    app.files.apply_probe_updates(
        dir_prober::ProbeOwner::FilesLeft,
        dir_prober::Update::Files(Vec::new(), false),
    );
    assert!(matches!(
        shell::handle(&key(K::F(4)), &mut app)?,
        Control::Quit
    ));
    assert!(matches!(app.foreground.take(),Some(ForegroundRequest::Editor(p)) if p==path));
    load(&mut app);
    assert!(matches!(
        shell::handle(&key(K::Char('ф')), &mut app)?,
        Control::Quit
    ));
    assert!(matches!(app.foreground.take(),Some(ForegroundRequest::Agent(p)) if p==root));
    app.set_embedded_focus(true);
    assert!(app.test_files_focus());
    assert!(matches!(
        app.embedded_input(&key(K::F(10))),
        Control::Changed
    ));
    assert!(!app.test_files_focus());
    let _ = app.embedded_input(&key(K::F(1)));
    assert!(app.navigation_open());
    Ok(())
}

#[cfg(test)]
impl WorkspaceApp {
    pub(super) fn wtw3_request_mkdir(&mut self, embedded: bool, path: PathBuf) {
        let _ = self.dispatch_file_action(
            if embedded {
                Origin::Embedded
            } else {
                Origin::Files
            },
            Some(A::RequestFsOp(file_manager::FsOp::Mkdir(
                path,
                "probe-dir".into(),
            ))),
        );
    }
}
