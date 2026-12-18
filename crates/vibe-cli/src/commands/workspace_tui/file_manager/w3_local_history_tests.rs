#![deny(unsafe_code)]
use super::super::local_history_sink::LocalHistorySink;
use super::*;
use crate::commands::tree::tui::{
    theme::{Theme, worktree_color::WorktreeColorPolicy},
    ui::editor::{HistoryEvent, PreDeleteReport},
};
use ratatui_core::{backend::TestBackend, terminal::Terminal};
use std::{fs, process::Command};
use vibe_wt::{
    WtEnv,
    local_history::{HistoryPrefs, LocalHistoryStore as Store},
};
fn restore(store: &Store, root: &Path, path: &str) {
    let key = root.to_str().unwrap();
    let records = store.list_deleted(key, None).unwrap();
    assert!(records.iter().any(|r| r.rel_path == Path::new(path)));
    store
        .restore_revision(root, key, Path::new(path), 1, "restore-test")
        .unwrap();
}
fn render(w: &mut FileManagerWidget, width: u16, height: u16, lang: UiLang) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|f| {
            w.draw(
                f.area(),
                f.buffer_mut(),
                &Theme::default(),
                &WorktreeColorPolicy {
                    color_heuristic: false,
                    monochrome_role: Default::default(),
                },
                &DirMetaCache::default(),
                lang,
            )
        })
        .unwrap();
    let buf = terminal.backend().buffer();
    (0..height)
        .map(|y| {
            let row: String = (0..width).map(|x| buf[(x, y)].symbol()).collect();
            assert_eq!(row.chars().count(), width as usize);
            format!("{}\n", row.trim_end())
        })
        .collect()
}
fn fixture(git: bool) -> (tempfile::TempDir, PathBuf, LocalHistorySink, Store) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap().join("work");
    fs::create_dir(&root).unwrap();
    let mut env = WtEnv::default();
    env.xdg_data_home = Some(dir.path().join("data"));
    let store = if git {
        assert!(
            Command::new("git")
                .args(["init", "-q"])
                .current_dir(&root)
                .status()
                .unwrap()
                .success()
        );
        Store::open_git(&root.join(".git"), HistoryPrefs::default()).unwrap()
    } else {
        Store::open_nogit(&env, HistoryPrefs::default()).unwrap()
    };
    (dir, root, LocalHistorySink::with_env(env), store)
}
fn save(sink: &dyn HistorySink, path: &Path, bytes: &[u8]) {
    use sha2::{Digest, Sha256};
    fs::write(path, bytes).unwrap();
    sink.record(HistoryEvent::Saved {
        path: Some(path.into()),
        sha256: Sha256::digest(bytes).into(),
        bytes: Some(bytes.into()),
    });
}
#[test]
fn saved_file_roundtrip() {
    let bytes: Vec<u8> = [0xff, 0xfe]
        .into_iter()
        .chain("one\r\nдва\n".encode_utf16().flat_map(u16::to_le_bytes))
        .collect();
    for git in [true, false] {
        for lang in [UiLang::En, UiLang::Ru] {
            let (_dir, root, sink, store) = fixture(git);
            let file = root.join("notes.txt");
            save(&sink, &file, &bytes);
            let status = FsOp::Delete(vec![file.clone()])
                .run_localized(std::slice::from_ref(&root), &sink, lang)
                .unwrap();
            assert!(status.ends_with("vwt history restore notes.txt 1"));
            assert!(!file.exists());
            restore(&store, &root, "notes.txt");
            assert_eq!(fs::read(file).unwrap(), bytes);
        }
    }
}
#[test]
fn directory_roundtrip() {
    let (_dir, root, sink, store) = fixture(true);
    fs::create_dir_all(root.join("docs/sub")).unwrap();
    let files = [("docs/a", "one\r\n"), ("docs/sub/b", "два\n")];
    for (name, data) in files {
        save(&sink, &root.join(name), data.as_bytes())
    }
    let status = FsOp::Delete(vec![root.join("docs")])
        .run_with_sink(std::slice::from_ref(&root), &sink)
        .unwrap();
    assert!(status.ends_with("vwt history deleted docs"));
    assert!(!root.join("docs").exists());
    for (name, data) in files {
        restore(&store, &root, name);
        assert_eq!(fs::read(root.join(name)).unwrap(), data.as_bytes())
    }
}
#[test]
fn renamed_file_roundtrip() {
    let (_dir, root, sink, store) = fixture(true);
    let a = root.join("a.txt");
    let b = root.join("b.txt");
    let roots = std::slice::from_ref(&root);
    save(&sink, &a, b"original");
    FsOp::Rename(a, "b.txt".into())
        .run_with_sink(roots, &sink)
        .unwrap();
    fs::write(&b, b"edited").unwrap();
    FsOp::Delete(vec![b.clone()])
        .run_with_sink(roots, &sink)
        .unwrap();
    let history = store
        .list_file(root.to_str().unwrap(), Path::new("b.txt"))
        .unwrap();
    assert!(history.entries.len() >= 2);
    restore(&store, &root, "b.txt");
    assert_eq!(fs::read(b).unwrap(), b"edited");
}
#[cfg(unix)]
#[test]
fn readonly_store_aborts_batch() {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, root, sink, _store) = fixture(true);
    let paths = [root.join("a"), root.join("b")];
    for p in &paths {
        fs::write(p, b"safe").unwrap();
    }
    let path = root.join(".git/vwt/history");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o500)).unwrap();
    let result = FsOp::Delete(paths.to_vec()).run_with_sink(&[root], &sink);
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(result.unwrap_err().to_string().contains("read-only"));
    for p in paths {
        assert_eq!(fs::read(p).unwrap(), b"safe")
    }
}
#[test]
fn cross_device_move_has_one_pair() {
    use crate::commands::tree::tui::ui::editor::HistoryOpKind as Op;
    #[derive(Default)]
    struct Trace(std::sync::Mutex<Vec<HistoryEvent>>);
    impl HistorySink for Trace {
        fn record(&self, event: HistoryEvent) {
            self.0.lock().unwrap().push(event)
        }
        fn capture_before_delete(&self, _: &[PathBuf]) -> Result<PreDeleteReport, String> {
            panic!("move must not capture delete")
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let src = root.join("a");
    let dst = root.join("b");
    fs::write(&src, b"move").unwrap();
    let trace = Trace::default();
    TransferPlan(TransferKind::Move, vec![src.clone()], vec![dst.clone()])
        .run_with_sink(
            &[root.into()],
            &AtomicBool::new(false),
            |_| panic!(),
            |_, _| {},
            true,
            &trace,
        )
        .unwrap();
    assert!(!src.exists());
    assert_eq!(fs::read(&dst).unwrap(), b"move");
    assert!(
        matches!(&trace.0.lock().unwrap()[..],[HistoryEvent::PreExternalOp{op:Op::Move,path:Some(p),dst:Some(d),op_id:Some(id),..},HistoryEvent::OpOutcome{op:Op::Move,path:Some(from),dst:Some(to),op_id,committed:true}] if p==&src && d==&dst && p==from && d==to && id==op_id)
    );
}
#[test]
fn bilingual_frames() {
    use ratatui_crossterm::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
    let out = std::env::var_os("VWT_FILES_CAPTURE_DIR").map(PathBuf::from);
    let mut index = String::from("# Files — Local History\n\n");
    for (width, height) in [(80, 24), (120, 30)] {
        for (locale, lang) in [("en", UiLang::En), ("ru", UiLang::Ru)] {
            let file = format!("{locale}-{width}x{height}-delete-progress.txt");
            index.push_str(&format!("- [{file}]({file})\n"));
            let progress = cancel_frame(width, height, lang);
            if let Some(out) = &out {
                fs::write(out.join(file), progress).unwrap();
            }
            for kind in ["file", "directory"] {
                for warning in [false, true] {
                    let (_dir, root, sink, _store) = fixture(true);
                    let dir = kind == "directory";
                    let ru = locale == "ru";
                    let name = if dir {
                        "docs"
                    } else if warning {
                        ".env"
                    } else {
                        "notes.txt"
                    };
                    let path = root.join(name);
                    if dir {
                        fs::create_dir(&path).unwrap();
                        fs::write(path.join("notes.txt"), b"text").unwrap();
                        if warning {
                            fs::write(path.join(".env"), b"private").unwrap()
                        }
                    } else {
                        fs::write(&path, b"text").unwrap()
                    }
                    let mut w =
                        FileManagerWidget::new(FileManagerMode::SinglePane, root.clone(), None);
                    w.set_history_sink(Arc::new(sink));
                    w.panes[0].marks.insert(path.clone());
                    w.handle(
                        &Event::Key(KeyEvent::new(KeyCode::F(8), KeyModifiers::NONE)),
                        &mut DirMetaCache::default(),
                    );
                    let mut capture = |stage: &str, frame: &str| {
                        let file = format!("{locale}-{width}x{height}-{kind}-{stage}.txt");
                        index.push_str(&format!("- [{file}]({file})\n"));
                        if let Some(out) = &out {
                            fs::write(out.join(file), frame).unwrap()
                        }
                    };
                    let frame = render(&mut w, width, height, lang);
                    let expected = match (ru, warning) {
                        (true, true) => "не вернуть",
                        (true, false) => "Перед удалением сохраним в локальную историю: 1",
                        (false, true) => "cannot undo",
                        (false, false) => "Saved to Local History before deletion: 1",
                    };
                    assert!(frame.contains(expected), "{frame}");
                    if warning {
                        let path = if dir {
                            Path::new("docs").join(".env")
                        } else {
                            PathBuf::from(".env")
                        };
                        let reason = lang.tr("secret, not saved", "секрет, не сохраняется");
                        assert!(
                            frame.contains(&format!("• {} — {reason}", path.display())),
                            "{frame}"
                        );
                        assert_eq!(frame.matches(".env").count(), 1);
                        if dir {
                            assert!(frame.contains("• docs "));
                        }
                    }
                    capture(if warning { "warning" } else { "confirm" }, &frame);
                    w.modal = Modal::None;
                    w.execute(FsOp::Delete(vec![path]), root);
                    let start = Instant::now();
                    while w.op.is_some() {
                        w.tick();
                        assert!(start.elapsed().as_secs() < 10);
                        std::thread::yield_now();
                    }
                    let frame = render(&mut w, width, height, lang);
                    if warning && !dir {
                        assert!(
                            frame.contains(if ru {
                                "не сохранено"
                            } else {
                                "not saved"
                            }),
                            "{frame}"
                        );
                    } else {
                        let cmd = if dir {
                            "vwt history deleted docs"
                        } else {
                            "vwt history restore notes.txt 1"
                        };
                        let prefix = if ru {
                            "Удалено · Вернуть:"
                        } else {
                            "Deleted · Recover:"
                        };
                        assert!(frame.contains(&format!("{prefix} {cmd}")), "{frame}");
                    }
                    if !warning {
                        capture("deleted", &frame)
                    }
                }
            }
        }
    }
    if let Some(out) = out {
        fs::write(out.join("INDEX.md"), index).unwrap()
    }
}

#[test]
fn no_space_aborts_entire_batch() {
    struct Full;
    impl HistorySink for Full {
        fn record(&self, _: HistoryEvent) {}
        fn capture_before_delete(&self, paths: &[PathBuf]) -> Result<PreDeleteReport, String> {
            assert_eq!(paths.len(), 2);
            Err("ENOSPC".into())
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let paths = [dir.path().join("a"), dir.path().join("b")];
    for path in &paths {
        fs::write(path, b"safe").unwrap();
    }
    let err = FsOp::Delete(paths.to_vec())
        .run_with_sink(&[dir.path().into()], &Full)
        .unwrap_err();
    assert!(err.to_string().contains("delete aborted: ENOSPC"));
    for path in paths {
        assert_eq!(fs::read(path).unwrap(), b"safe");
    }
}

#[test]
fn refresh_prunes_deleted_marks_before_probe() {
    let (_dir, root, sink, _store) = fixture(false);
    let mut w = FileManagerWidget::new(FileManagerMode::SinglePane, root.clone(), None);
    let path = root.join("marked.txt");
    fs::write(&path, b"text").unwrap();
    w.panes[0].marks.insert(path.clone());
    let labels = [(UiLang::En, "1 marked"), (UiLang::Ru, "Отмечено: 1")];
    for (lang, label) in labels {
        assert!(render(&mut w, 80, 24, lang).contains(label));
    }
    FsOp::Delete(vec![path])
        .run_with_sink(&[root], &sink)
        .unwrap();
    w.refresh();
    assert!(w.panes[0].marks.is_empty());
    for (lang, label) in labels {
        assert!(!render(&mut w, 80, 24, lang).contains(label));
    }
}

fn cancel_frame(width: u16, height: u16, lang: UiLang) -> String {
    use ratatui_crossterm::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
    use std::{sync::Mutex, time::Duration};
    struct Paused(LocalHistorySink, SyncSender<()>, Mutex<Receiver<()>>);
    impl HistorySink for Paused {
        fn record(&self, _: HistoryEvent) {}
        fn capture_before_delete_cancellable(
            &self,
            paths: &[PathBuf],
            cancel: &AtomicBool,
            progress: &(dyn Fn(usize, usize) + Send + Sync),
        ) -> Result<PreDeleteReport, String> {
            self.0
                .capture_before_delete_cancellable(paths, cancel, &|done, total| {
                    progress(done, total);
                    if done == 1 {
                        self.1.send(()).unwrap();
                        self.2
                            .lock()
                            .unwrap()
                            .recv_timeout(Duration::from_secs(10))
                            .unwrap();
                    }
                })
        }
    }
    let (_dir, root, sink, store) = fixture(true);
    let paths = [root.join("one"), root.join("two")];
    for p in &paths {
        fs::write(p, b"safe").unwrap();
    }
    let mut w = FileManagerWidget::new(FileManagerMode::SinglePane, root.clone(), None);
    let (ready, rx) = sync_channel(1);
    let (resume, wait) = sync_channel(1);
    w.set_history_sink(Arc::new(Paused(sink, ready, Mutex::new(wait))));
    w.lang = lang;
    w.execute(FsOp::Delete(paths.to_vec()), root.clone());
    rx.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(w.tick() && w.captures());
    let frame = render(&mut w, width, height, lang);
    assert!(
        frame.contains(lang.tr(
            "Saving to Local History: 1/2 (Esc cancel)",
            "Сохранение в локальную историю: 1/2 (Esc отмена)"
        )),
        "{frame}"
    );
    w.handle(
        &Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
        &mut DirMetaCache::default(),
    );
    resume.send(()).unwrap();
    let start = Instant::now();
    while w.op.is_some() {
        w.tick();
        assert!(start.elapsed().as_secs() < 10);
        std::thread::yield_now();
    }
    assert_eq!(w.status, lang.tr("Delete cancelled", "Удаление отменено"));
    assert!(!w.captures());
    for path in paths {
        assert_eq!(fs::read(path).unwrap(), b"safe");
    }
    assert!(
        store
            .list_deleted(root.to_str().unwrap(), None)
            .unwrap()
            .is_empty()
    );
    frame
}
#[test]
fn esc_mid_capture_preserves_entire_batch() {
    cancel_frame(80, 24, UiLang::En);
}
