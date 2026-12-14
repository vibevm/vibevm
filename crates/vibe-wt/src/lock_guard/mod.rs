//! Bounded, read-only worktree holder observations. A negative probe describes its scope, not every possible writer.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
#[cfg(windows)]
mod identity_windows;
mod kill;
#[cfg(unix)]
mod probe_unix;
#[cfg(windows)]
mod probe_windows;
use crate::error::{WtError, WtResult};
pub use kill::clear_with_consent;
use serde::Serialize;
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ScanScope {
    #[default]
    CurrentUser,
    AllUsers,
}
impl ScanScope {
    pub(crate) fn for_strict(strict: bool) -> Self {
        if strict {
            Self::AllUsers
        } else {
            Self::CurrentUser
        }
    }
}

/// Completeness within the platform's stated probe scope.
/// ```
/// use vibe_wt::lock_guard::Coverage;
/// assert_ne!(Coverage::Partial,Coverage::CompleteForProbe);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Coverage {
    CompleteForProbe,
    Partial,
    Unavailable,
}
/// An observed process. Never use a deserialized or caller-supplied PID to authorize a signal.
/// ```
/// fn pid(h: &vibe_wt::lock_guard::Holder)->u32 { h.pid }
/// ```
#[derive(Debug, Clone, Serialize)]
pub struct Holder {
    pub pid: u32,
    pub start_time: u64,
    pub comm: String,
    pub evidence: PathBuf,
    pub protected: bool,
}
/// Structured inspection report for human or JSON rendering.
/// ```
/// fn blocked(r:&vibe_wt::lock_guard::Inspection)->bool { !r.hard_blockers.is_empty() }
/// ```
#[derive(Debug, Serialize)]
pub struct Inspection {
    pub coverage: Coverage,
    pub holders: Vec<Holder>,
    pub hard_blockers: Vec<String>,
    pub weak_markers: Vec<PathBuf>,
    pub remediation: Vec<String>,
}
impl Inspection {
    pub(crate) fn clear(&self) -> bool {
        self.coverage == Coverage::CompleteForProbe
            && self.holders.is_empty()
            && self.hard_blockers.is_empty()
    }
    fn problem(&mut self, msg: impl Into<String>) {
        if self.coverage == Coverage::CompleteForProbe {
            self.coverage = Coverage::Partial;
        }
        if self.remediation.len() < 8 {
            self.remediation.push(msg.into());
        }
    }
}
const GIT_MARKERS: &[&str] = &[
    "index.lock",
    "HEAD.lock",
    "locked",
    "MERGE_HEAD",
    "REBASE_HEAD",
    "rebase-merge",
    "rebase-apply",
    "sequencer",
    "CHERRY_PICK_HEAD",
    "REVERT_HEAD",
    "BISECT_LOG",
];
pub(crate) fn mutation_error(path: &Path, err: WtError) -> WtError {
    let blocked = match &err {
        WtError::Io { source, .. } => matches!(
            source.kind(),
            io::ErrorKind::PermissionDenied | io::ErrorKind::ResourceBusy
        ),
        WtError::Git { stderr, .. } => {
            let msg = stderr.to_ascii_lowercase();
            ["permission denied", "resource busy", "access is denied"]
                .iter()
                .any(|needle| msg.contains(needle))
        }
        _ => false,
    };
    if blocked {
        refused(
            path,
            format!(
                "{err}; close holding applications or retry with --strict-locks to inspect all users"
            ),
        )
    } else {
        err
    }
}
pub(crate) fn refused(path: &Path, why: impl Into<String>) -> WtError {
    WtError::SafetyGate {
        gate: "worktree-preflight".into(),
        path: path.into(),
        reason: why.into(),
    }
}
fn marker(path: &Path, r: &mut Inspection) -> bool {
    match fs::symlink_metadata(path) {
        Ok(_) => true,
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Err(e) => {
            r.problem(format!(
                "cannot inspect {}: {e}; verify permissions",
                path.display()
            ));
            false
        }
    }
}
/// Inspect canonical `(worktree, gitdir)` pairs in one process pass. Retry only until `wait` expires.
/// ```
/// use std::time::Duration;
/// assert!(vibe_wt::lock_guard::inspect(&[], Duration::ZERO).is_err());
/// ```
pub fn inspect(endpoints: &[(&Path, &Path)], wait: Duration) -> WtResult<Inspection> {
    inspect_scoped(endpoints, wait, ScanScope::CurrentUser)
}
pub(crate) fn inspect_scoped(
    endpoints: &[(&Path, &Path)],
    wait: Duration,
    scope: ScanScope,
) -> WtResult<Inspection> {
    #[cfg(not(target_os = "linux"))]
    let _ = scope;
    let (rt, _) = endpoints
        .first()
        .ok_or_else(|| refused(Path::new("."), "no worktree to inspect"))?;
    let end = Instant::now()
        .checked_add(wait)
        .ok_or_else(|| refused(rt, "wait duration out of range"))?;
    loop {
        let mut r = Inspection {
            coverage: Coverage::CompleteForProbe,
            holders: vec![],
            hard_blockers: vec![],
            weak_markers: vec![],
            remediation: vec![],
        };
        let mut roots = Vec::new();
        let mut files = Vec::new();
        for &(root, admin) in endpoints {
            let root = root.canonicalize().map_err(|e| WtError::io(root, e))?;
            let admin = admin.canonicalize().map_err(|e| WtError::io(admin, e))?;
            if !root.is_dir() || !admin.is_dir() {
                return Err(refused(&root, "missing worktree or registration"));
            }
            for name in GIT_MARKERS {
                let p = admin.join(name);
                if marker(&p, &mut r) {
                    r.hard_blockers.push(format!(
                        "{}: finish Git operation or confirm and resolve stale lock manually",
                        p.display()
                    ));
                }
            }
            for name in [
                ".idea",
                ".vscode",
                ".orca",
                "target/.cargo-lock",
                "target/debug/.cargo-lock",
                "target/release/.cargo-lock",
            ] {
                let p = root.join(name);
                if marker(&p, &mut r) {
                    r.weak_markers.push(p.clone());
                    if name.ends_with(".cargo-lock") {
                        files.push(p);
                    }
                }
            }
            for p in [admin.join("index"), admin.join("HEAD"), root.join(".git")] {
                if marker(&p, &mut r) && p.is_file() {
                    files.push(p);
                }
            }
            roots.push(root);
        }
        let now = Instant::now();
        let deadline = if wait.is_zero() {
            now + Duration::from_secs(2)
        } else {
            end.min(now + Duration::from_secs(2))
        };
        #[cfg(target_os = "linux")]
        probe_unix::scan(&roots, &files, deadline, &mut r, scope);
        #[cfg(all(unix, not(target_os = "linux")))]
        probe_unix::scan(&roots, &files, deadline, &mut r);
        #[cfg(windows)]
        probe_windows::scan(&roots, &files, deadline, &mut r);
        #[cfg(not(any(unix, windows)))]
        {
            r.coverage = Coverage::Unavailable;
        }
        r.holders.sort_by_key(|h| h.pid);
        r.holders.dedup_by_key(|h| h.pid);
        if !r.holders.is_empty() {
            r.remediation
                .push("Close listed applications and terminals; retry the inspection.".into());
        }
        if r.clear() || Instant::now() >= end {
            return Ok(r);
        }
        std::thread::sleep(
            Duration::from_millis(100).min(end.saturating_duration_since(Instant::now())),
        );
    }
}
pub(crate) fn require(
    endpoints: &[(&Path, &Path)],
    wait: Duration,
    scope: ScanScope,
) -> WtResult<()> {
    let r = inspect_scoped(endpoints, wait, scope)?;
    if r.clear() {
        Ok(())
    } else {
        Err(refused(
            endpoints[0].0,
            format!("inspection blocked: {r:?}"),
        ))
    }
}
