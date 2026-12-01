//! A scoped invocation history. The guard excludes another writer of the same
//! ID; it says nothing about the effects of another invocation.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-073#OPERATION-RECORD-WRITE");

use crate::{cli::Cli, output::sink};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::{Mutex, OnceLock},
};
use tempfile::NamedTempFile;
use vibe_wire::generated::operation_record::{OperationRecord, State};

static HOME: OnceLock<Option<PathBuf>> = OnceLock::new();
static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);

pub(crate) fn record_home() -> Option<&'static Path> {
    HOME.get_or_init(|| vibe_core::settings::settings_dir()?.canonicalize().ok())
        .as_deref()
}

struct Active {
    path: PathBuf,
    record: OperationRecord,
    _guard: vibe_safefs::LockGuard,
}

fn refusal(code: &str, status: u8) -> ExitCode {
    sink::err_line(&serde_json::json!({"ok":false,"code":code,"error":code}).to_string());
    ExitCode::from(status)
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-073#OPERATION-RECORD-WRITE"
)]
pub(crate) fn begin(cli: &Cli) -> Result<(), ExitCode> {
    let home = record_home();
    let Some(id) = &cli.operation_id else {
        return Ok(());
    };
    if !cli.json {
        return Err(refusal("operation_id_requires_json", 2));
    }
    if id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(refusal("operation_id_invalid", 2));
    }
    let unwritable = || refusal("operation_record_unwritable", 1);
    let home = home.ok_or_else(unwritable)?;
    let cwd = std::env::current_dir()
        .and_then(fs::canonicalize)
        .map_err(|_| unwritable())?;
    let home_str = home.to_str().ok_or_else(unwritable)?;
    let cwd_str = cwd.to_str().ok_or_else(unwritable)?;
    let (scrubber, argv) = sink::Scrubber::argv(
        std::env::args_os()
            .skip(1)
            .map(|s| s.to_string_lossy().into_owned()),
    );
    // These are exact scope/lookup fields. If redacting one would change its
    // identity, refuse rather than persisting the secret or inventing a scope.
    if [home_str, cwd_str, id]
        .iter()
        .any(|v| scrubber.text(v) != **v)
    {
        return Err(unwritable());
    }
    let project = vibe_safefs::Project::open(home).map_err(|_| unwritable())?;
    let guard = project
        .try_lock(&format!("operation-{id}.lock"))
        .map_err(|_| unwritable())?
        .ok_or_else(|| refusal("operation_running", 2))?;
    let directory = project
        .dir(&["operations"], true)
        .map_err(|_| unwritable())?;
    let path = directory.join(&format!("{id}.json"));
    match fs::symlink_metadata(&path) {
        Ok(_) => return Err(refusal("operation_id_exists", 2)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        Err(_) => return Err(unwritable()),
    }
    let holder = vibe_lifecycle::LeaseHolder::current();
    let record = OperationRecord {
        protocol: "vibe-operation/1".into(),
        id: id.clone(),
        state: State::Running,
        machine: scrubber.text(&holder.machine),
        home: home_str.into(),
        cwd: cwd_str.into(),
        pid: holder.pid,
        argv,
        invoked_by: cli.invoked_by.as_deref().map(|s| scrubber.text(s)),
        started: holder.started,
        ended: None,
        exit_code: None,
        documents: vec![],
        error: None,
    };
    publish(&path, &record, true).map_err(|_| unwritable())?;
    *ACTIVE.lock().unwrap_or_else(|p| p.into_inner()) = Some(Active {
        path,
        record,
        _guard: guard,
    });
    sink::start_capture(scrubber);
    Ok(())
}

fn publish(path: &Path, record: &OperationRecord, initial: bool) -> io::Result<()> {
    let mut tmp = NamedTempFile::new_in(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    serde_json::to_writer(tmp.as_file_mut(), record)?;
    if initial {
        tmp.persist_noclobber(path)?;
    } else {
        tmp.persist(path)?;
    }
    Ok(())
}

pub(crate) fn finish(exit: ExitCode) {
    let Some(active) = ACTIVE.lock().unwrap_or_else(|p| p.into_inner()).take() else {
        return;
    };
    // ExitCode has no stable numeric accessor. All CLI exit codes are u8.
    let code = (0..=u8::MAX)
        .find(|&n| ExitCode::from(n) == exit)
        .unwrap_or(1);
    let capture = sink::take_capture();
    if terminal(active.record, code, capture, |r| {
        publish(&active.path, r, false)
    })
    .is_err()
    {
        sink::err_line(
            r#"{"code":"operation_record_finalize_failed","warning":"terminal outcome was not saved"}"#,
        );
    }
    // Keep ownership through publication and the diagnostic, including errors.
    drop(active._guard);
}

fn terminal(
    mut record: OperationRecord,
    code: u8,
    capture: sink::Captured,
    write: impl FnOnce(&OperationRecord) -> io::Result<()>,
) -> io::Result<()> {
    record.state = match code {
        0 => State::Finished,
        130 => State::Stopped,
        _ => State::Failed,
    };
    record.ended = Some(vibe_core::timestamp::now_utc());
    record.exit_code = Some(code.into());
    record.documents = capture.documents;
    record.error = capture.error;
    write(&record)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn final_write_failure_preserves_unknown_outcome() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("op.json");
        let running = OperationRecord {
            protocol: "vibe-operation/1".into(),
            id: "op".into(),
            state: State::Running,
            machine: "here".into(),
            home: "/home".into(),
            cwd: "/cwd".into(),
            pid: 1,
            argv: vec![],
            invoked_by: None,
            started: "start".into(),
            ended: None,
            exit_code: None,
            documents: vec![],
            error: None,
        };
        publish(&path, &running, true).unwrap();
        let original = fs::read(&path).unwrap();
        let result = terminal(running.clone(), 0, sink::Captured::default(), |r| {
            publish(&path.join("impossible"), r, false)
        });
        assert!(result.is_err());
        assert_eq!(fs::read(&path).unwrap(), original);
        assert_eq!(
            serde_json::from_slice::<OperationRecord>(&original).unwrap(),
            running
        );
    }
}
