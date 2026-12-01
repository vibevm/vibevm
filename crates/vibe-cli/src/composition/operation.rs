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

mod correlate;
pub(crate) use correlate::running_id;

static HOME: OnceLock<Option<PathBuf>> = OnceLock::new();
static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);

pub(crate) fn record_home() -> Option<&'static Path> {
    HOME.get_or_init(|| vibe_core::settings::settings_dir()?.canonicalize().ok())
        .as_deref()
}

pub(crate) fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

pub(crate) fn record_path(home: &Path, id: &str) -> PathBuf {
    home.join("operations").join(format!("{id}.json"))
}

fn invalid(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

fn history_directory(home: &Path) -> io::Result<Option<PathBuf>> {
    let dir = home.join("operations");
    match fs::symlink_metadata(&dir) {
        Ok(m) if m.is_dir() && dir.canonicalize()? == dir => Ok(Some(dir)),
        Ok(_) => Err(invalid(
            "operations is not a regular directory under the settings root",
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

pub(crate) fn read(path: &Path, home: &Path) -> io::Result<Option<OperationRecord>> {
    Ok(read_snapshot(path, home)?.map(|(record, _)| record))
}

#[derive(PartialEq, Eq)]
struct Snapshot {
    bytes: Vec<u8>,
    #[cfg(unix)]
    identity: (u64, u64),
    created: Option<std::time::SystemTime>,
    modified: Option<std::time::SystemTime>,
}

fn read_snapshot(path: &Path, home: &Path) -> io::Result<Option<(OperationRecord, Snapshot)>> {
    use std::io::Read;
    let Some(dir) = history_directory(home)? else {
        return Ok(None);
    };
    if path.parent() != Some(&dir) {
        return Err(invalid("record outside the operations directory"));
    }
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if !meta.is_file() || path.canonicalize()? != path {
        return Err(invalid("not a regular unlinked record file"));
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let mut file = options.open(path)?;
    let opened = file.metadata()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if !opened.is_file()
            || opened.nlink() != 1
            || (opened.dev(), opened.ino()) != (meta.dev(), meta.ino())
        {
            return Err(invalid("record is linked or changed before reading"));
        }
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let r: OperationRecord =
        serde_json::from_slice(&bytes).map_err(|_| invalid("invalid operation record JSON"))?;
    if r.protocol != "vibe-operation/1"
        || !valid_id(&r.id)
        || path != record_path(home, &r.id)
        || Some(r.home.as_str()) != home.to_str()
        || !Path::new(&r.cwd).is_absolute()
    {
        return Err(invalid("invalid record protocol, identity or scope"));
    }
    let timestamp = |s: &str| {
        chrono::DateTime::parse_from_rfc3339(s).map_err(|_| invalid("invalid operation timestamp"))
    };
    timestamp(&r.started)?;
    let ended = r.ended.as_deref().map(timestamp).transpose()?;
    let valid = match (&r.state, r.exit_code) {
        (State::Running | State::Lost, None) => ended.is_none(),
        (State::Finished, Some(0))
        | (State::Stopped, Some(130))
        | (State::Failed, Some(1..=129 | 131..=255)) => ended.is_some(),
        _ => false,
    };
    if !valid {
        return Err(invalid("inconsistent operation state, end or exit code"));
    }
    Ok(Some((
        r,
        Snapshot {
            bytes,
            #[cfg(unix)]
            identity: {
                use std::os::unix::fs::MetadataExt;
                (opened.dev(), opened.ino())
            },
            created: opened.created().ok(),
            modified: opened.modified().ok(),
        },
    )))
}

pub(crate) fn all(home: &Path) -> io::Result<Vec<OperationRecord>> {
    let Some(dir) = history_directory(home)? else {
        return Ok(Vec::new());
    };
    let mut records = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_none_or(|ext| ext != "json") {
            continue;
        }
        records.push(
            read(&path, home)
                .and_then(|r| r.ok_or_else(|| invalid("record disappeared during listing")))
                .map_err(|e| {
                    io::Error::new(
                        e.kind(),
                        format!("cannot read the operation record `{}`: {e}", path.display()),
                    )
                })?,
        );
    }
    Ok(records)
}

const KEEP_DAYS: i64 = 30;
const KEEP_RECORDS: usize = 200;

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-073#OPERATION-RETENTION")]
fn prune(home: &Path, active_id: &str) {
    prune_at(home, active_id, &vibe_core::timestamp::now_utc(), || ());
}

fn prune_at(home: &Path, active_id: &str, now: &str, after_scan: impl FnOnce()) {
    use chrono::{DateTime, TimeDelta};
    let Some(cutoff) = DateTime::parse_from_rfc3339(now)
        .ok()
        .and_then(|now| now.checked_sub_signed(TimeDelta::days(KEEP_DAYS)))
    else {
        return;
    };
    let Ok(Some(dir)) = history_directory(home) else {
        return;
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let Ok(project) = vibe_safefs::Project::open(home) else {
        return;
    };
    let mut expired = Vec::new();
    let mut recent = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|ext| ext != "json")
            || path.file_stem().is_some_and(|id| id == active_id)
        {
            continue;
        }
        let Ok(Some((record, snapshot))) = read_snapshot(&path, home) else {
            continue;
        };
        // Use the state on disk. A liveness projection is never a terminal outcome.
        if !matches!(
            record.state,
            State::Finished | State::Failed | State::Stopped
        ) {
            continue;
        }
        let Some(ended) = record
            .ended
            .as_deref()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        else {
            continue;
        };
        if ended < cutoff {
            expired.push((record.id, path, snapshot));
        } else if let Ok(started) = DateTime::parse_from_rfc3339(&record.started) {
            recent.push((started, (record.id, path, snapshot)));
        }
    }
    recent
        .sort_unstable_by(|(a, (id_a, ..)), (b, (id_b, ..))| b.cmp(a).then_with(|| id_b.cmp(id_a)));
    after_scan();
    for (id, path, before) in expired
        .into_iter()
        .chain(recent.into_iter().skip(KEEP_RECORDS).map(|(_, r)| r))
    {
        let Ok(Some(_guard)) = project.try_lock(&format!("operation-{id}.lock")) else {
            continue;
        };
        if let Ok(Some((_, current))) = read_snapshot(&path, home)
            && current == before
        {
            let _ = fs::remove_file(&path);
        }
    }
}

pub(crate) fn observed(record: OperationRecord, machine: &str) -> OperationRecord {
    use vibe_app::ProcessTable;
    crate::cli::observed_with(record, machine, |pid| {
        matches!(
            crate::commands::app::processes::HostProcesses.probe(pid),
            vibe_app::ProcessState::Gone
        )
        .then_some(false)
    })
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
    if matches!(cli.command, crate::cli::Command::Operations(_)) {
        return Ok(());
    }
    let Some(id) = &cli.operation_id else {
        return Ok(());
    };
    if !cli.json {
        return Err(refusal("operation_id_requires_json", 2));
    }
    if !valid_id(id) {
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
    let project = vibe_safefs::Project::open(home).map_err(|_| unwritable())?;
    let guard = project
        .try_lock(&format!("operation-{id}.lock"))
        .map_err(|_| unwritable())?
        .ok_or_else(|| refusal("operation_running", 2))?;
    let path = record_path(home, id);
    let holder = vibe_lifecycle::LeaseHolder::current();
    if let Some(record) =
        read(&path, home).map_err(|_| refusal("operation_record_unreadable", 2))?
    {
        return Err(history_exit(record, &holder.machine, cwd_str, &argv));
    }
    // Never persist a redacted lookup key or substitute a different scope.
    if [home_str, cwd_str, id]
        .iter()
        .any(|v| scrubber.text(v) != **v)
    {
        return Err(unwritable());
    }
    let directory = project
        .dir(&["operations"], true)
        .map_err(|_| unwritable())?;
    let path = directory.join(&format!("{id}.json"));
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
    prune(home, id);
    publish(&path, &record, true).map_err(|_| unwritable())?;
    *ACTIVE.lock().unwrap_or_else(|p| p.into_inner()) = Some(Active {
        path,
        record,
        _guard: guard,
    });
    sink::start_capture(scrubber);
    Ok(())
}

/// Retrieve recorded output only. The caller still owns the ID guard, and
/// returning from `begin` here bypasses both command dispatch and capture.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-073#OPERATION-RETRY")]
fn history_exit(record: OperationRecord, machine: &str, cwd: &str, argv: &[String]) -> ExitCode {
    let record = observed(record, machine);
    let reject = |code: &str, why: &str| {
        sink::err_line(
            &serde_json::json!({"ok":false, "code":code, "error":why,
            "fix":format!("vibe operations show {} --json", record.id)})
            .to_string(),
        );
        ExitCode::from(2)
    };
    if argv
        .iter()
        .chain(&record.argv)
        .any(|s| s == "--set" || s.starts_with("--set=") || s.contains("://***@"))
        || std::env::args_os()
            .skip(1)
            .ne(argv.iter().map(std::ffi::OsString::from))
    {
        return reject(
            "operation_identity_unverifiable",
            "redacted arguments cannot establish invocation identity",
        );
    }
    if record.machine != machine || record.cwd != cwd || record.argv != argv {
        return reject(
            "operation_id_conflict",
            "the invocation scope or arguments differ",
        );
    }
    match record.state {
        State::Running => {
            return reject(
                "operation_running",
                "completion is unconfirmed; inspect the operation owner's state before any further action",
            );
        }
        State::Lost => {
            return reject(
                "operation_outcome_unknown",
                "effects may be partial; inspect the operation owner's state and recovery procedure",
            );
        }
        State::Finished | State::Failed | State::Stopped => (),
    }
    let Some(code) = record.exit_code.and_then(|n| u8::try_from(n).ok()) else {
        return refusal("operation_record_unreadable", 2);
    };
    for doc in record.documents {
        sink::out_line(&serde_json::Value::from(doc).to_string());
    }
    if let Some(error) = record.error {
        sink::err_line(&error.to_string());
    }
    ExitCode::from(code)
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
    fn retention_fixed_clock_and_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        fs::create_dir(home.join("operations")).unwrap();
        let plant = |id: &str, ended: &str| {
            let path = record_path(&home, id);
            let row = serde_json::json!({"protocol":"vibe-operation/1", "id":id, "home":home,
                "cwd":home, "state":"finished", "machine":"local", "pid":1, "argv":[], "invoked_by":null,
                "started":"2026-10-01T00:00:00Z", "ended":ended, "exit_code":0, "documents":[], "error":null});
            fs::write(&path, serde_json::to_vec(&row).unwrap()).unwrap();
            path
        };
        let boundary = plant("BOUNDARY", "2026-11-01T00:00:00Z");
        let expired = plant("EXPIRED", "2026-10-31T23:59:59Z");
        let changed = plant("CHANGED", "2026-10-30T00:00:00Z");
        prune_at(&home, "NEW", "unparseable", || {
            panic!("no scan with invalid clock")
        });
        assert!(expired.is_file());
        let mut replacement = fs::read(&changed).unwrap();
        replacement.push(b'\n'); // Same typed record, different snapshot bytes.
        prune_at(&home, "NEW", "2026-12-01T00:00:00Z", || {
            let mut staged = NamedTempFile::new_in(changed.parent().unwrap()).unwrap();
            std::io::Write::write_all(&mut staged, &replacement).unwrap();
            staged.persist(&changed).unwrap();
        });
        assert!(boundary.is_file());
        assert!(!expired.exists());
        assert_eq!(fs::read(changed).unwrap(), replacement);
    }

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
