#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::ui::editor::{HistoryEvent, HistoryOpKind as Op};
use sha2::{Digest, Sha256};
use std::{io::Read, path::Path, sync::Arc};
use vibe_wt::local_history::HistoryPrefs;

pub(super) fn opened(sink: &dyn HistorySink, path: &Path, raw: Arc<[u8]>) {
    sink.record(HistoryEvent::Opened {
        path: Some(path.into()),
        sha256: Sha256::digest(&raw).into(),
        bytes: Some(raw),
    });
}

pub(super) fn saved(sink: &dyn HistorySink, path: &Path, raw: Arc<[u8]>) {
    sink.record(HistoryEvent::Saved {
        path: Some(path.into()),
        sha256: Sha256::digest(&raw).into(),
        bytes: Some(raw),
    });
}

// Capture precisely the input consumed by the bounded Markdown decoder.
struct Capture {
    file: fs::File,
    raw: Vec<u8>,
}
impl Read for Capture {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.file.read(buf)?;
        self.raw.extend_from_slice(&buf[..n]);
        Ok(n)
    }
}

type MarkdownInput = (String, EncodingInfo, Eol, &'static str);
pub(super) fn open_markdown(
    path: &Path,
    sink: &dyn HistorySink,
) -> Result<(Option<(u64, SystemTime)>, MarkdownInput)> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok((None, file_edit_prompt::read_markdown(std::io::empty())?));
        }
        m => {
            regular(&m?)?;
        }
    }
    let file = options().read(true).open(path)?;
    let stamp = regular(&file.metadata()?)?;
    let mut capture = Capture {
        file,
        raw: Vec::new(),
    };
    let input = file_edit_prompt::read_markdown(&mut capture)?;
    opened(sink, path, capture.raw.into());
    Ok((Some(stamp), input))
}

fn snapshot(path: &Path, limit: u64) -> Option<Arc<[u8]>> {
    regular(&fs::symlink_metadata(path).ok()?).ok()?;
    let file = options().read(true).open(path).ok()?;
    let (size, _) = regular(&file.metadata().ok()?).ok()?;
    if size > limit {
        return None;
    }
    let mut raw = Vec::new();
    file.take(size.saturating_add(1))
        .read_to_end(&mut raw)
        .ok()?;
    (raw.len() as u64 == size).then(|| raw.into())
}

fn changed(sink: &dyn HistorySink, path: &Path, raw: Arc<[u8]>) {
    sink.record(HistoryEvent::ExternalChange {
        path: Some(path.into()),
        sha256: Sha256::digest(&raw).into(),
        bytes: Some(raw),
    });
}

pub(super) fn conflict(sink: &dyn HistorySink, path: &Path) {
    if let Some(raw) = snapshot(path, HistoryPrefs::default().max_save_bytes) {
        changed(sink, path, raw);
    }
}

fn operation(
    sink: &dyn HistorySink,
    path: &Path,
    op: Op,
    label: &str,
    run: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let op_id = format!("foreground-{}-{nanos}", std::process::id());
    sink.record(HistoryEvent::PreExternalOp {
        op: op.clone(),
        path: Some(path.into()),
        dst: None,
        op_id: Some(op_id.clone()),
        label: label.into(),
    });
    let result = run();
    sink.record(HistoryEvent::OpOutcome {
        op,
        path: Some(path.into()),
        dst: None,
        op_id,
        committed: result.is_ok(),
    });
    result
}

pub(in super::super) fn shell(
    sink: &dyn HistorySink,
    path: &Path,
    label: &str,
    run: impl FnOnce() -> Result<()>,
) -> Result<()> {
    operation(sink, path, Op::Shell, label, run)
}

pub(in super::super) fn editor(
    sink: &dyn HistorySink,
    path: &Path,
    run: impl FnOnce() -> Result<()>,
) -> Result<()> {
    const LIMIT: u64 = 10 << 20;
    let before = snapshot(path, LIMIT);
    if let Some(raw) = &before {
        opened(sink, path, raw.clone());
    }
    operation(sink, path, Op::ExternalEditor, "external editor", || {
        let result = run();
        if let Some(after) = snapshot(path, LIMIT)
            && before.as_ref() != Some(&after)
        {
            changed(sink, path, after);
        }
        result
    })
}

#[cfg(test)]
mod tests {
    use super::super::super::local_history_sink::LocalHistorySink;
    use super::*;
    use ratatui_crossterm::crossterm::event::{KeyEvent, KeyModifiers};
    use std::sync::Mutex;
    use vibe_wt::{
        WtEnv,
        local_history::{HistoryReason, LocalHistoryStore},
    };

    fn roundtrip(name: &str, markdown: bool, initial: &[u8], saved: &[u8]) -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().canonicalize()?;
        let path = root.join(name);
        fs::write(&path, initial)?;
        let mut env = WtEnv::default();
        env.home = Some(root.clone());
        env.vibe_settings = Some(root.join("settings"));
        let mut app = WorkspaceApp::new(Screen::Files, None, root.clone(), None, true);
        app.history_sink = Arc::new(LocalHistorySink::with_env(env.clone()));
        assert!(app.install_editor(Origin::Files, path.clone(), None, markdown, false));
        for k in [K::End, K::Char('!'), K::F(2)] {
            app.edit_event(&Event::Key(KeyEvent::new(k, KeyModifiers::NONE)), false);
        }
        assert_eq!(fs::read(path)?, saved);
        app.history_sink.flush();
        let store = LocalHistoryStore::open_nogit(&env, HistoryPrefs::default())?;
        for (index, reason, expected) in [
            (1, HistoryReason::Save, saved),
            (2, HistoryReason::Open, initial),
        ] {
            let (entry, bytes) =
                store.show_revision(root.to_str().unwrap(), Path::new(name), index)?;
            assert_eq!(entry.reason, reason);
            assert_eq!(bytes, expected);
        }
        Ok(())
    }

    #[test]
    fn source_exact_revisions() -> Result<()> {
        roundtrip("mixed.txt", false, b"A\r\nB\n", b"A!\r\nB\n")?;
        roundtrip(
            "wide.txt",
            false,
            b"\xff\xfeA\0\r\0\n\0B\0\n\0",
            b"\xff\xfeA\0!\0\r\0\n\0B\0\n\0",
        )
    }
    #[test]
    fn markdown_exact_revisions() -> Result<()> {
        roundtrip(
            "notes.md",
            true,
            b"# Title\r\nbody\r\n",
            b"# Title!\r\nbody\r\n",
        )
    }

    #[derive(Default)]
    struct Events(Mutex<Vec<HistoryEvent>>);
    impl HistorySink for Events {
        fn record(&self, event: HistoryEvent) {
            self.0.lock().unwrap().push(event);
        }
    }

    #[test]
    fn refused_save_captures_external_bytes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("file.txt");
        fs::write(&path, "old")?;
        let app = WorkspaceApp::new(Screen::Files, None, dir.path().into(), None, true);
        let mut session = FileEditSession::open(path.clone(), Origin::Files, None, &app, false)?;
        let sink = Events::default();
        let raw = b"external\r\n";
        fs::write(&path, raw)?;
        assert!(session.save(false, &sink, app.lang).is_err());
        assert_eq!(fs::read(&path)?, raw);
        assert_eq!(
            *sink.0.lock().unwrap(),
            [HistoryEvent::ExternalChange {
                path: Some(path),
                sha256: Sha256::digest(raw).into(),
                bytes: Some(raw.as_slice().into())
            }]
        );
        Ok(())
    }

    #[test]
    fn external_editor_brackets_changes_and_skips_noop() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("file.txt");
        fs::write(&path, "before")?;
        let sink = Events::default();
        editor(&sink, &path, || Ok(fs::write(&path, "after")?))?;
        editor(&sink, &path, || Ok(()))?;
        assert!(matches!(sink.0.lock().unwrap().as_slice(), [
            HistoryEvent::Opened {bytes: Some(a), ..},
            HistoryEvent::PreExternalOp {op: Op::ExternalEditor, op_id: Some(id), ..},
            HistoryEvent::ExternalChange {bytes: Some(b), ..},
            HistoryEvent::OpOutcome {op_id, committed:true, ..},
            HistoryEvent::Opened {..}, HistoryEvent::PreExternalOp {..}, HistoryEvent::OpOutcome {committed:true,..}
        ] if a.as_ref() == b"before" && b.as_ref() == b"after" && id == op_id));
        Ok(())
    }
}
