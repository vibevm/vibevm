#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::{file_manager::FileManagerAction as A, *};
#[derive(Clone, Copy)]
pub(super) enum Origin {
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
        if matches!(event, Event::Mouse(m) if m.kind == ratatui_crossterm::crossterm::event::MouseEventKind::Moved)
        {
            return Control::Continue;
        }
        self.files.comparison.inspection_only = self.is_selector() || self.worktree_job_running();
        let action = self.files.handle(event, &mut self.dir_cache);
        self.dispatch_file_action(Origin::Files, action)
    }
    pub(super) fn embedded_input(&mut self, event: &Event) -> Control<AppEvent> {
        let old = self.embedded_files.active_root().to_owned();
        self.embedded_files.comparison.inspection_only =
            self.is_selector() || self.worktree_job_running();
        let action = self.embedded_files.handle(event, &mut self.dir_cache);
        let new = self.embedded_files.active_root().to_owned();
        if old != new {
            self.notify_embedded_navigated(old, new);
        }
        self.dispatch_file_action(Origin::Embedded, action)
    }
    fn dispatch_file_action(&mut self, origin: Origin, action: Option<A>) -> Control<AppEvent> {
        self.dispatch_file_action_with(origin, action, self.worktree_job_running())
    }
    pub(super) fn dispatch_file_action_with(
        &mut self,
        origin: Origin,
        action: Option<A>,
        lifecycle_busy: bool,
    ) -> Control<AppEvent> {
        let operational = matches!(
            action,
            Some(
                A::RunExternalEditor(_)
                    | A::LaunchApp(_)
                    | A::EditFile(..)
                    | A::RequestFsOp(_)
                    | A::RequestTransfer(_)
                    | A::RequestShellCmd(..)
            )
        );
        if self.is_selector() && operational {
            return self.inspection_only();
        }
        let widget = match origin {
            Origin::Files => &mut self.files,
            Origin::Embedded => &mut self.embedded_files,
        };
        match action {
            Some(A::DispatchShellKey(code, mods)) => {
                use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};
                if mods == KeyModifiers::SHIFT
                    && let KeyCode::Char(c @ '1'..='3') = code
                    && let Some(target) = Screen::from_shift_digit(c as u8 - b'0', Screen::Projects)
                {
                    self.navigate(target, NavIntent::Plain);
                    return Control::Changed;
                }
            }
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

            Some(A::Notify(s)) => widget.status = s,
            _ if operational && lifecycle_busy => {
                widget.status = "Worktree operation in progress; Files operation refused".into()
            }
            Some(A::LaunchApp(mut cmd)) => {
                if !lifecycle_busy
                    && let Err(e) = std::thread::Builder::new()
                        .name("open-in-app".into())
                        .spawn(move || {
                            let _ = cmd.status();
                        })
                {
                    widget.status = e.to_string();
                }
            }
            Some(A::RunExternalEditor(p)) => return self.open_editor(origin, p, None),
            Some(A::EditFile(p, line)) => return self.open_editor(origin, p, line),
            Some(A::RequestFsOp(op)) => widget.execute(op, self.root.clone()),
            Some(A::RequestTransfer(plan)) => widget.execute_transfer(plan, self.root.clone()),
            Some(A::RequestShellCmd(cwd, cmd)) => widget.execute_shell_cmd(cwd, cmd),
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
    app.set_editor_prefs_for_test(EditorPrefs {
        prefer_external: false,
        ..app.editor_prefs
    });
    assert!(matches!(
        shell::handle(&key(K::F(4)), &mut app)?,
        Control::Changed
    ));
    assert!(app.file_edit_open() && app.active_editor_minimap_style().is_some());
    let _ = shell::handle(&key(K::Esc), &mut app)?;
    app.set_editor_prefs_for_test(EditorPrefs {
        prefer_external: true,
        ..app.editor_prefs
    });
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
#[test]
fn mc_wire_a_selector_and_lifecycle_refuse_fsop_transfer_and_shell() -> Result<()> {
    use file_manager::{FsOp, TransferKind, TransferPlan};
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().to_owned();
    std::fs::write(root.join("source"), b"x")?;
    for busy in [false, true] {
        let mut app = WorkspaceApp::new(Screen::Files, None, root.clone(), None, true);
        if !busy {
            app.purpose = Purpose::SelectWorktree {
                originating_common: root.join(".git"),
                selected: None,
            };
        }
        for origin in [Origin::Files, Origin::Embedded] {
            for action in [
                A::RequestFsOp(FsOp::Mkdir(root.clone(), "dir".into())),
                A::RequestTransfer(TransferPlan(
                    TransferKind::Copy,
                    vec![root.join("source")],
                    vec![root.join("copy")],
                )),
                A::RequestShellCmd(root.clone(), "echo x > out".into()),
            ] {
                let _ = app.dispatch_file_action_with(origin, Some(action), busy);
                assert!(!app.files.is_busy() && !app.embedded_files.is_busy());
                assert!(
                    ["dir", "copy", "out"]
                        .iter()
                        .all(|p| !root.join(p).exists())
                );
            }
        }
    }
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

use anyhow::ensure;
use std::{fs, io::Write, path::Path, time::SystemTime};
pub(super) fn parent(path: &Path) -> Result<&Path> {
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    ensure!(
        fs::symlink_metadata(dir)?.is_dir(),
        "Expected a real parent directory"
    );
    Ok(dir)
}
pub(super) fn options() -> fs::OpenOptions {
    let mut opts = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.custom_flags(0x00200000);
    }
    opts
}
pub(super) fn regular(m: &fs::Metadata) -> Result<(u64, SystemTime)> {
    ensure!(
        m.is_file(),
        "Expected a regular file, not a link or directory"
    );
    Ok((m.len(), m.modified()?))
}
pub(super) fn write_printwd_file(path: &Path, dir: &Path) -> Result<()> {
    parent(path)?;
    if let Ok(m) = fs::symlink_metadata(path) {
        regular(&m)?;
    }
    let mut f = options().write(true).create(true).open(path)?;
    regular(&f.metadata()?)?;
    f.set_len(0)?;
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        f.write_all(dir.as_os_str().as_bytes())?;
    }
    #[cfg(not(unix))]
    write!(f, "{}", dir.display())?;
    Ok(f.write_all(b"\n")?)
}
