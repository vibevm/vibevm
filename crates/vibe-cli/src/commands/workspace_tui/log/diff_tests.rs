#![deny(unsafe_code)]
use super::super::tests_screen::{event, git as run, key, loaded, repo, snapshot, wait};
use super::*;
use UiLang::{En, Ru};
use std::fs;

fn ready(s: &mut LogScreenState) {
    wait(s, LogScreenState::diff_ready);
}
fn active(s: &LogScreenState) -> &LogDiff {
    s.diff.as_deref().unwrap()
}
fn working(p: &Path) -> LogScreenState {
    let mut s = loaded(p);
    s.history(modals::History::Working, false);
    ready(&mut s);
    let mut env = WtEnv::empty();
    env.config_path = Some(p.join("prefs.toml"));
    env.xdg_data_home = Some(p.join("data"));
    s.diff.as_mut().unwrap().env = env;
    s
}
fn commit(p: &Path) {
    run(p, &["add", "-A"]);
    run(p, &["commit", "-qm", "update"]);
}
#[test]
fn selected_file_and_manifest_navigation() {
    let tmp = repo();
    let p = tmp.path();
    for name in ["a.rs", "b.rs", "c.rs"] {
        fs::write(p.join(name), name).unwrap();
    }
    commit(p);
    let mut s = loaded(p);
    s.focus = Pane::Details;
    s.file = 1;
    for k in [K::F(3), K::Enter] {
        key(&mut s, k);
        ready(&mut s);
        assert_eq!(active(&s).bytes, (vec![], b"b.rs".to_vec()));
        assert!(snapshot(&s, 120, 36, En, Tier::T3).contains("b.rs (2/3)"));
        for (code, mods, path) in [
            (K::Down, M::ALT, "c.rs"),
            (K::Up, M::ALT, "b.rs"),
            (K::Char('K'), M::SHIFT, "a.rs"),
            (K::Char('J'), M::SHIFT, "b.rs"),
            (K::Char(']'), M::NONE, "c.rs"),
            (K::F(7), M::SHIFT, "b.rs"),
            (K::F(7), M::NONE, "c.rs"),
        ] {
            s.handle(&event(code, mods), false, En);
            assert!(matches!(
                active(&s).view.borrow().source(),
                DiffLimitState::Loading(_)
            ));
            ready(&mut s);
            assert_eq!(active(&s).bytes.1, path.as_bytes());
        }
        key(&mut s, K::F(10));
        assert!(!s.diff_open());
    }
}
#[test]
fn lazy_worktree_limits_and_show_anyway() {
    let tmp = repo();
    let p = tmp.path();
    fs::write(p.join("src/b"), "base").unwrap();
    commit(p);
    fs::write(p.join("src/a"), "changed").unwrap();
    let path = p.join("src/b");
    fs::write(&path, "placeholder").unwrap();
    let mut s = working(p);
    assert_eq!(active(&s).bytes.1, b"changed");
    // Modify the second file after the first one was loaded: no prefetched patch.
    fs::write(&path, "x".repeat(DEFAULT_DIFF_MAX_BYTES + 1)).unwrap();
    key(&mut s, K::Char('J'));
    ready(&mut s);
    assert!(matches!(
        active(&s).view.borrow().source(),
        DiffLimitState::TooLarge {
            hard_capped: false,
            ..
        }
    ));
    assert!(active(&s).bytes.1.is_empty());
    key(&mut s, K::Enter);
    ready(&mut s);
    assert_eq!(active(&s).bytes.1.len(), DEFAULT_DIFF_MAX_BYTES + 1);
    assert!(active(&s).view.borrow().document().is_some());
    for (data, hard) in [
        ("x\n".repeat(10001), false),
        ("x".repeat(HARD_DIFF_MAX_BYTES + 1), true),
    ] {
        fs::write(&path, data).unwrap();
        for k in ['K', 'J'] {
            key(&mut s, K::Char(k));
            ready(&mut s);
        }
        assert!(
            matches!(active(&s).view.borrow().source(),DiffLimitState::TooLarge{hard_capped,..} if *hard_capped==hard)
        );
        key(&mut s, K::Enter);
        ready(&mut s);
        assert_eq!(active(&s).view.borrow().document().is_none(), hard);
    }
}
#[test]
fn root_rename_deleted_and_read_only_comparisons() {
    let tmp = repo();
    let p = tmp.path();
    run(p, &["checkout", "--orphan", "fresh"]);
    commit(p);
    let mut s = loaded(p);
    key(&mut s, K::F(3));
    ready(&mut s);
    assert_eq!(active(&s).bytes, (vec![], b"hello\n".to_vec()));
    key(&mut s, K::Esc);
    run(p, &["mv", "src/a", "src/renamed file"]);
    commit(p);
    let mut s = loaded(p);
    let a = s.commits[1].oid.clone();
    let b = s.commits[0].oid.clone();
    for kind in [
        ComparisonKind::LoadCommitDiff(b.clone()),
        ComparisonKind::DiffTwoCommits(a, b),
    ] {
        s.start_diff(kind);
        ready(&mut s);
        assert!(
            matches!(s.active_diff_external_spec(),Some([DiffSideSpec::Revision{rel_path:a,..},DiffSideSpec::Revision{rel_path:b,..}]) if a=="src/a" && b=="src/renamed file")
        );
        assert_eq!(active(&s).bytes.0, b"hello\n");
        for code in [K::F(8), K::Char('u'), K::Char('U'), K::Char('e')] {
            assert!(matches!(
                s.handle(&event(code, M::NONE), false, En),
                LogAction::Handled
            ));
            assert!(active(&s).prompt.is_none());
            assert_eq!(active(&s).notice.as_deref(), Some("Read-only comparison"));
        }
        key(&mut s, K::Esc);
    }
    fs::remove_file(p.join("src/renamed file")).unwrap();
    let s = working(p);
    assert_eq!(active(&s).bytes, (b"hello\n".to_vec(), vec![]));
    assert!(!active(&s).writable);
}
#[test]
fn localized_shared_layout_modes_and_editor() {
    let tmp = repo();
    let p = tmp.path();
    let path = p.join("example.rs");
    fs::write(&path, "let value = old;\n").unwrap();
    commit(p);
    fs::write(&path, "let value = new;\n").unwrap();
    let mut s = working(p);
    for lang in [En, Ru] {
        for tier in [Tier::T3, Tier::T0] {
            for _ in 0..2 {
                let text = snapshot(&s, 120, 36, lang, tier);
                assert!(text.contains(lang.tr("words:", "слова:")), "{text}");
                assert!(text.contains("old") && text.contains("new"), "{text}");
                assert!(
                    text.lines()
                        .last()
                        .unwrap()
                        .trim_end()
                        .ends_with(lang.tr("Help", "Справка")),
                    "{text}"
                );
                if tier == Tier::T0 {
                    assert!(text.contains("->") && !text.contains('·'), "{text}");
                }
                let hints = text.lines().last().unwrap();
                assert!(hints.contains(lang.tr("]: next", "]: далее")), "{hints}");
                assert!(
                    hints.contains(lang.tr("Esc: close", "Esc: закрыть")),
                    "{hints}"
                );
                assert!(!hints.contains("F7:") && !hints.contains("F10:"));
                let split = active(&s).view.borrow().layout.split();
                key(&mut s, K::Char('v'));
                snapshot(&s, 120, 36, lang, tier);
                assert_ne!(split, active(&s).view.borrow().layout.split());
            }
            snapshot(&s, 64, 24, lang, tier);
            s.handle(&event(K::Char('v'), M::NONE), false, lang);
            assert!(snapshot(&s, 64, 24, lang, tier).contains("80"));
            key(&mut s, K::Home);
        }
    }
    assert!(
        matches!(s.handle(&event(K::Char('e'),M::NONE),false,En),LogAction::Edit(p,Some(1)) if p==path)
    );
    key(&mut s, K::Char('W'));
    ready(&mut s);
    assert_ne!(
        active(&s).view.borrow().prefs.whitespace,
        WhitespaceMode::None
    );
}
#[test]
fn capture_failure_is_not_consent_and_disabled_history_requires_consent() {
    for disabled in [false, true] {
        let tmp = repo();
        let p = tmp.path();
        let path = p.join("src/a");
        fs::write(&path, "dirty\n").unwrap();
        let mut s = working(p);
        if disabled {
            fs::write(p.join("prefs.toml"), "[history]\nenabled=false").unwrap();
        } else {
            fs::create_dir_all(p.join(".git/vwt")).unwrap();
            fs::write(p.join(".git/vwt/history"), "block").unwrap();
        }
        for code in [K::Char('u'), K::Char('U')] {
            key(&mut s, K::Home);
            key(&mut s, K::Down);
            key(&mut s, code);
            assert_eq!(
                active(&s).prompt.as_ref().unwrap().kind,
                if disabled {
                    ModalKind::Danger
                } else {
                    ModalKind::Message
                }
            );
            assert!(s.active_diff_external_spec().is_none());
            key(&mut s, K::Enter);
            assert_eq!(fs::read(&path).unwrap(), b"dirty\n");
        }
        if disabled {
            key(&mut s, K::Char('u'));
            key(&mut s, K::Tab);
            key(&mut s, K::Enter);
            ready(&mut s);
            assert_eq!(fs::read(path).unwrap(), b"hello\n");
        }
    }
}
#[test]
fn captured_hunk_line_and_whole_file() {
    for code in [K::Char('u'), K::Char('U'), K::F(8)] {
        let tmp = repo();
        let p = tmp.path();
        let path = p.join("src/a");
        fs::write(&path, "first\r\nsecond").unwrap();
        commit(p);
        fs::write(&path, "FIRST\r\nSECOND").unwrap();
        let mut s = working(p);
        key(&mut s, K::Down);
        key(&mut s, code);
        if code == K::F(8) {
            assert_eq!(active(&s).prompt.as_ref().unwrap().kind, ModalKind::Danger);
            assert_eq!(fs::read(&path).unwrap(), b"FIRST\r\nSECOND");
            key(&mut s, K::Tab);
            key(&mut s, K::Enter);
        }
        ready(&mut s);
        assert!(p.join(".git/vwt/history").exists());
        assert_eq!(
            fs::read(path).unwrap(),
            if code == K::Char('U') {
                b"first\r\nSECOND"
            } else {
                b"first\r\nsecond"
            }
        );
    }
}

use crate::commands::workspace_tui::{
    ForegroundRequest, Screen, WorkspaceApp, foreground::external_diff::ExternalDiffError, shell,
};

fn send(app: &mut WorkspaceApp, code: K, mods: M) {
    let _ = shell::handle(&event(code, mods), app).unwrap();
}
fn external(app: &mut WorkspaceApp, command: &str) {
    send(app, K::Char('d'), M::ALT);
    let Some(ForegroundRequest::ExternalDiff(mut request)) = app.foreground.take() else {
        panic!("No request on {:?}", app.active)
    };
    request.command_override = Some(command.into());
    ForegroundRequest::ExternalDiff(request).run(app).unwrap();
}
#[test]
fn external_diff_hosts_and_editor_return() {
    let tmp = repo();
    let p = tmp.path();
    let path = p.join("src/a");
    fs::write(&path, "one\ntwo\nthree\n").unwrap();
    commit(p);
    let mut app = WorkspaceApp::new(Screen::Worktrees, None, p.into(), None, true);
    app.lang = En;
    let left = p.join(".git/left");
    fs::write(&left, "one\ntwo\nthree\n").unwrap();
    for screen in [Screen::Log, Screen::Commit, Screen::Files, Screen::Branches] {
        app.active = screen;
        fs::write(&path, "one\ntwo\nbefore\n").unwrap();
        match screen {
            Screen::Log => {
                app.log = working(p);
                send(&mut app, K::Char('?'), M::NONE);
                assert!(app.help.open);
                send(&mut app, K::Esc, M::NONE);
                send(&mut app, K::Home, M::NONE);
                for _ in 0..6 {
                    if active(&app.log).view.borrow().current_right_line() == Some(3) {
                        break;
                    }
                    send(&mut app, K::Down, M::NONE);
                }
                app.editor_prefs.prefer_external = false;
                send(&mut app, K::Char('e'), M::NONE);
                assert_eq!(app.active_editor_path(), Some(path.clone()));
                assert_eq!(app.return_stack.peek().unwrap().screen, Screen::Log);
                let crate::commands::workspace_tui::Source(e) =
                    &app.file_edit.as_ref().unwrap().editor
                else {
                    panic!()
                };
                assert_eq!(e.position().line, 2);
                send(&mut app, K::Esc, M::NONE);
                assert!(!app.file_edit_open());
                assert_eq!(app.active, Screen::Log);
                ready(&mut app.log);
            }
            Screen::Commit => {
                app.commit.load_sync_for_test(p);
                send(&mut app, K::Tab, M::NONE);
            }
            _ => {
                let c = if screen == Screen::Files {
                    &mut app.files.comparison
                } else {
                    &mut app.branches.comparison
                };
                c.open(
                    DiffSideSpec::File(left.clone()),
                    DiffSideSpec::File(path.clone()),
                );
                c.pair_mut().unwrap().wait_ready();
            }
        }
        for k in [K::Esc, K::Enter] {
            external(&mut app, "");
            assert_eq!(
                app.external_error.as_ref().unwrap().error,
                ExternalDiffError::NotConfigured
            );
            let mut b = Buffer::empty(Rect::new(0, 0, 120, 36));
            shell::draw(b.area, &mut b, &mut app);
            let text = b.content.iter().map(|c| c.symbol()).collect::<String>();
            assert!(
                text.contains("[ Close ]")
                    && text.contains("[ Open settings ]")
                    && text.contains("Enter: confirm"),
                "{text}"
            );
            if k == K::Enter {
                send(&mut app, K::Tab, M::NONE);
            }
            send(&mut app, k, M::NONE);
            assert!(app.external_error.is_none() && app.diff_focused());
        }
        #[cfg(unix)]
        {
            use crate::commands::tree::tui::ui::editor::{HistoryEvent, HistorySink};
            #[derive(Default)]
            struct Events(std::sync::Mutex<Vec<HistoryEvent>>);
            impl HistorySink for Events {
                fn record(&self, event: HistoryEvent) {
                    self.0.lock().unwrap().push(event);
                }
            }
            let sink = Arc::new(Events::default());
            app.set_history_sink(sink.clone());
            external(
                &mut app,
                r#"/bin/sh -c 'printf after > "$2"' stub {left} {right}"#,
            );
            assert!(app.external_error.is_none());
            assert_eq!(fs::read(&path).unwrap(), b"after");
            assert!(
                matches!(sink.0.lock().unwrap().as_slice(), [HistoryEvent::Opened {..}, HistoryEvent::PreExternalOp {op_id:Some(id),..}, HistoryEvent::ExternalChange {..}, HistoryEvent::OpOutcome {op_id, committed:true,..}] if id == op_id)
            );
            match screen {
                Screen::Log => ready(&mut app.log),
                Screen::Commit => {
                    let start = std::time::Instant::now();
                    while app.commit.external_sides().is_none() {
                        app.commit.poll();
                        assert!(start.elapsed().as_secs() < 10);
                        std::thread::yield_now();
                    }
                }
                Screen::Files => app.files.pair_mut().unwrap().wait_ready(),
                _ => app.branches.comparison.pair_mut().unwrap().wait_ready(),
            }
            let mut b = Buffer::empty(Rect::new(0, 0, 120, 36));
            shell::draw(b.area, &mut b, &mut app);
            let text = b.content.iter().map(|c| c.symbol()).collect::<String>();
            assert!(text.contains("after"), "{screen:?}: {text}");
        }
    }
}
