#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::ui::editor::HistoryEvent;
use std::{fs, sync::Mutex};

#[derive(Default)]
struct Events(Mutex<Vec<HistoryEvent>>);
impl HistorySink for Events {
    fn record(&self, event: HistoryEvent) {
        self.0.lock().unwrap().push(event);
    }
}

fn revision() -> ExternalDiffSide {
    ExternalDiffSide::TempBytes {
        suggested_name: "../bad\\a..b\nc.rs".into(),
        bytes: b"revision".to_vec(),
    }
}
fn request() -> ExternalDiffRequest {
    ExternalDiffRequest {
        left: revision(),
        right: revision(),
        command_override: None,
    }
}

#[test]
fn errors_are_localized_messages() {
    for (cmd, tty, expected) in [
        (None, false, Error::NotConfigured),
        (Some("   "), true, Error::NotConfigured),
        (Some("'oops"), true, Error::InvalidCommand),
        (Some("compare"), false, Error::NotTerminal),
        (
            Some("/nonexistent-dir-vwt/no-such-program"),
            true,
            Error::SpawnFailed,
        ),
    ] {
        let error = request().execute(&Events::default(), cmd, tty).unwrap_err();
        assert_eq!(error, expected);
        for lang in [UiLang::En, UiLang::Ru] {
            let spec = error.to_message_modal(lang, false);
            assert_eq!(spec.kind, ModalKind::Message);
            assert_eq!(
                spec.buttons.last().unwrap().label,
                lang.tr("Close", "Закрыть")
            );
            assert_eq!(spec.blocks.len(), 3);
            if expected == Error::NotConfigured {
                assert_eq!(spec.buttons.len(), 2);
                assert_eq!(
                    spec.buttons[0].label,
                    lang.tr("Open settings", "Открыть настройки")
                );
                assert_eq!(spec.focused_button, 0);
                assert_eq!(spec.hint_entries[0].key, "←/→");
                assert_eq!(
                    error.to_message_modal(lang, true).hint_entries[0].key,
                    "Left/Right"
                );
                assert!(
                    matches!(spec.blocks[2], ModalBlock::Note(text) if text.contains("meld {left} {right}") && !text.contains("settings.toml"))
                );
            } else {
                assert_eq!(spec.buttons.len(), 1);
                assert_eq!(spec.hint_entries[0].key, "Enter, Esc");
            }
        }
    }
}

#[test]
fn temporary_files_are_private_and_removed_on_unwind() {
    let mut path = PathBuf::new();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut files = Session::default();
        path = files.prepare("left", revision()).unwrap();
        panic!("simulated unwind");
    }));
    assert!(result.is_err());
    assert_eq!(path.file_name().unwrap(), "left-a_b_c.rs");
    assert!(!path.parent().unwrap().exists());
}

#[cfg(unix)]
#[test]
fn placeholders_are_single_pass_and_lossless() {
    use std::os::unix::ffi::OsStrExt;
    let left = Path::new(std::ffi::OsStr::from_bytes(b"x\xff{right}"));
    let right = Path::new("two words");
    let args = arguments(
        &editor_words("'--file={left}:{right}' \"{right}\" {unknown}").unwrap(),
        left,
        right,
    );
    assert_eq!(args.len(), 3);
    assert_eq!(args[0].as_bytes(), b"--file=x\xff{right}:two words");
    assert_eq!(args[1], "two words");
    assert_eq!(args[2], "{unknown}");
}

#[cfg(unix)]
#[test]
fn launch_literal_arguments_private_files_and_exit_codes() {
    let dir = tempfile::tempdir().unwrap();
    let report = dir.path().join("report");
    let script = dir.path().join("probe.py");
    fs::write(
        &script,
        r#"import pathlib, sys
_, report, code, literal, left, right = sys.argv
assert literal == '$(echo pwn); false'
a, b = map(pathlib.Path, (left, right))
assert a.parent == b.parent and a != b
assert a.parent.name.startswith('vwt-diff-')
assert a.parent.stat().st_mode & 0o777 == 0o700
for path in (a, b):
    assert path.suffix == '.rs' and path.read_bytes() == b'revision'
    assert path.stat().st_mode & 0o777 == 0o600
pathlib.Path(report).write_text(str(a.parent))
sys.exit(int(code))
"#,
    )
    .unwrap();
    for code in 0..=2 {
        let cmd = format!(
            "python3 -I '{}' '{}' {code} '$(echo pwn); false'",
            script.display(),
            report.display()
        );
        let result = request().execute(&Events::default(), Some(&cmd), true);
        if code == 2 {
            let error = result.unwrap_err();
            assert_eq!(error, Error::ExitStatus(2));
            assert_eq!(
                error.to_message_modal(UiLang::En, false).kind,
                ModalKind::Message
            );
        } else {
            assert_eq!(
                result,
                Ok(ExternalDiffOutcome::Completed {
                    reloaded_right: None
                })
            );
        }
        assert!(!Path::new(&fs::read_to_string(&report).unwrap()).exists());
        fs::remove_file(&report).unwrap();
    }
}

#[cfg(unix)]
#[test]
fn worktree_edit_is_bracketed_and_returns_reload_path() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("$(echo pwn); false");
    fs::write(&path, "old").unwrap();
    let sink = Events::default();
    let req = ExternalDiffRequest {
        right: ExternalDiffSide::WorktreeFile(path.clone()),
        ..request()
    };
    let result = req.execute(&sink, Some("/bin/cp '{left}' '{right}'"), true);
    assert_eq!(
        result,
        Ok(ExternalDiffOutcome::Completed {
            reloaded_right: Some(path.clone())
        })
    );
    assert_eq!(fs::read(&path).unwrap(), b"revision");
    assert!(matches!(sink.0.lock().unwrap().as_slice(), [
        HistoryEvent::Opened {bytes: Some(before), ..},
        HistoryEvent::PreExternalOp {op_id: Some(id), ..},
        HistoryEvent::ExternalChange {bytes: Some(after), ..},
        HistoryEvent::OpOutcome {op_id, committed: true, ..},
    ] if before.as_ref() == b"old" && after.as_ref() == b"revision" && id == op_id));
}
