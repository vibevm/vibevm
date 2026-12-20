#![deny(unsafe_code)]
//! Versioned commit journal extension keyed by operation id. Pin the old index
//! tree with an unreachable-by-branches commit whose parent is the old tip.
use super::{
    commit_op::{command, commit_error as bad, input, text},
    staging_op::IndexGuard,
    *,
};
use crate::ops_promote::journal;
use sha2::{Digest, Sha256};
use std::fs;
#[derive(Serialize, Deserialize)]
struct Record {
    version: u32,
    worktree: PathBuf,
    branch: Option<String>,
    before: Option<String>,
    after: String,
    prior: Option<Vec<u8>>,
    modified: Option<std::time::SystemTime>,
    checksum: String,
    prior_digest: String,
    post_digest: String,
    pin: String,
    layout: Option<serde_json::Value>,
    #[serde(default)]
    post_layout: Option<serde_json::Value>,
}
pub(crate) struct Snapshot {
    file: PathBuf,
    reference: String,
    pin: String,
}
impl Snapshot {
    pub(super) fn publish(
        &self,
        repo: &RepoContext,
        p: &Path,
        next: &Path,
        lock: &changelist_io::Lock,
        guard: &mut IndexGuard,
    ) -> WtResult<()> {
        let c = &repo.git_common_dir;
        let mut r =
            journal::load::<Record>(&self.file)?.ok_or_else(|| bad("missing undo snapshot"))?;
        let tree = ChangeTree::inspect_index(repo, p, Some(next))?;
        let live = live::Live::inspect_index(repo, p, &tree, Some(next))?;
        if layout(c)? != r.layout {
            return Err(bad("changelist drift during commit"));
        }
        let result = (|| {
            live.store.publish_live(&live, p, lock)?;
            r.post_layout = layout(c)?;
            journal::json(&self.file, &r)?;
            guard.publish(true)
        })();
        if result.is_err() {
            restore_layout(c, &r.layout)?;
        }
        result
    }
    pub(crate) fn retire(&self, p: &Path) {
        if command(p, None, &["update-ref", "-d", &self.reference, &self.pin]).is_ok() {
            let _ = fs::remove_file(&self.file);
        }
    }
}
fn paths(common: &Path, id: &str) -> WtResult<(PathBuf, String)> {
    if id.is_empty()
        || id.contains("..")
        || id.starts_with(char::from(46))
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == 46 || matches!(c, b'-' | b'_'))
    {
        return Err(bad("invalid undo id"));
    }
    Ok((
        common.join("vwt/undo-index").join(format!("{id}.json")),
        format!("refs/vwt/undo-pin/{id}"),
    ))
}
fn digest(p: &Path, idx: Option<&Path>) -> WtResult<String> {
    Ok(format!(
        "{:x}",
        Sha256::digest(command(p, idx, &["ls-files", "-v", "-s", "-z"])?)
    ))
}
fn checksum(b: Option<&[u8]>) -> String {
    b.map(|v| format!("{:x}", Sha256::digest(v)))
        .unwrap_or_else(|| "absent".into())
}
fn layout(c: &Path) -> WtResult<Option<serde_json::Value>> {
    journal::load(&c.join("vwt/changelists.json"))
}
fn restore_layout(common: &Path, value: &Option<serde_json::Value>) -> WtResult<()> {
    if layout(common)? == *value {
        return Ok(());
    }
    let file = common.join("vwt/changelists.json");
    if let Some(value) = value {
        journal::json(&file, value)
    } else {
        fs::remove_file(&file).map_err(|e| WtError::io(&file, e))
    }
}
fn prune(common: &Path, p: &Path) -> WtResult<()> {
    let live = crate::ops_journal::list_entries(common)?;
    for id in text(command(
        p,
        None,
        &[
            "for-each-ref",
            "--format=%(refname:strip=3)",
            "refs/vwt/undo-pin/",
        ],
    )?)?
    .lines()
    {
        if live
            .iter()
            .any(|e| e.op_id == id && e.undone_at_ms.is_none() && e.undoable)
        {
            continue;
        }
        let (file, reference) = paths(common, id)?;
        if let Some(record) = journal::load::<Record>(&file)? {
            Snapshot {
                file,
                reference,
                pin: record.pin,
            }
            .retire(p)
        }
    }
    Ok(())
}
#[allow(clippy::too_many_arguments)]
pub(super) fn save(
    repo: &RepoContext,
    p: &Path,
    id: &str,
    next: &Path,
    old_tree: &str,
    guard: &IndexGuard,
    new: &str,
    old: Option<&str>,
    branch: Option<&str>,
) -> WtResult<Snapshot> {
    let common = &repo.git_common_dir;
    let (file, reference) = paths(common, id)?;
    journal::dir(&common.join("vwt/undo-index"))?;
    prune(common, p)?;
    let mut args = vec!["commit-tree", old_tree];
    if let Some(h) = old {
        args.extend(["-p", h]);
    }
    let output = input(p, next, &args, b"Private index snapshot\n")?;
    if !output.status.success() {
        return Err(bad(String::from_utf8_lossy(&output.stderr)));
    }
    let pin = text(output.stdout)?;
    let record = Record {
        version: 1,
        worktree: p.into(),
        branch: branch.map(str::to_owned),
        before: old.map(str::to_owned),
        after: new.into(),
        prior: guard.prior.clone(),
        modified: guard.modified()?,
        checksum: checksum(guard.prior.as_deref()),
        prior_digest: digest(p, None)?,
        post_digest: digest(p, Some(next))?,
        pin: pin.clone(),
        layout: layout(common)?,
        post_layout: None,
    };
    journal::json(&file, &record)?;
    command(
        p,
        None,
        &["update-ref", &reference, &pin, &"0".repeat(pin.len())],
    )?;
    Ok(Snapshot {
        file,
        reference,
        pin,
    })
}
fn check_publication(p: &Path, c: &Path, after: &str) -> WtResult<()> {
    let refs = text(command(
        p,
        None,
        &[
            "for-each-ref",
            "--contains",
            after,
            "--format=%(refname)",
            "refs/remotes/",
        ],
    )?)?;
    if !refs.is_empty() {
        return Err(bad(format!("already pushed: {refs}")));
    }
    for tip in remote_ops::pushed_tips(c)? {
        if tip == after {
            return Err(bad("already pushed by vwt"));
        }
        if optional_commit(p, &tip)? {
            let out = crate::run_git(p, &["merge-base", "--is-ancestor", after, &tip], &[], None)?;
            if out.success {
                return Err(bad("reachable from a pushed tip"));
            }
            if out.status_code != Some(1) {
                return Err(bad("cannot verify pushed ancestry"));
            }
        }
    }
    eprintln!(
        "warning: external git push status is unknown; only local publication evidence was checked"
    );
    Ok(())
}
fn optional_commit(p: &Path, tip: &str) -> WtResult<bool> {
    Ok(crate::run_git(
        p,
        &["cat-file", "-e", &format!("{tip}^{{commit}}")],
        &[],
        None,
    )?
    .success)
}
pub(crate) struct Restore {
    guard: IndexGuard,
    present: bool,
    common: PathBuf,
    prior_layout: Option<serde_json::Value>,
    post_layout: Option<serde_json::Value>,
    snapshot: Snapshot,
    _lists: Option<changelist_io::Lock>,
    _gate: Option<fs::File>,
}
impl Restore {
    pub(crate) fn prepare(
        c: &Path,
        p: &Path,
        id: &str,
        after: &str,
        before: Option<&str>,
        branch: Option<&str>,
        dry: bool,
    ) -> WtResult<Self> {
        let gate = (!dry).then(|| journal::lease(c)).transpose()?;
        let lists = (!dry)
            .then(|| changelist_io::acquire(&c.join("vwt")))
            .transpose()?;
        let mut guard = IndexGuard::acquire(p, dry)?;
        let (file, reference) = paths(c, id)?;
        let r =
            journal::load::<Record>(&file)?.ok_or_else(|| bad("missing undo index snapshot"))?;
        if r.version != 1
            || r.worktree != p
            || r.branch.as_deref() != branch
            || r.before.as_deref() != before
            || r.after != after
            || r.checksum != checksum(r.prior.as_deref())
            || text(command(p, None, &["rev-parse", "--verify", &reference])?)? != r.pin
        {
            return Err(bad("corrupt or mismatched undo snapshot"));
        }
        if digest(p, None)? != r.post_digest {
            return Err(bad("index drifted after the recorded commit"));
        }
        let post_layout = r.post_layout.or_else(|| r.layout.clone());
        if post_layout != layout(c)? {
            return Err(bad("changelist layout drifted after the recorded commit"));
        }
        check_publication(p, c, after)?;
        if let Some(bytes) = &r.prior {
            let tmp = tempfile::tempdir().map_err(|e| WtError::io(p, e))?;
            let idx = tmp.path().join("prior");
            fs::write(&idx, bytes).map_err(|e| WtError::io(&idx, e))?;
            if digest(p, Some(&idx))? != r.prior_digest {
                return Err(bad("corrupt prior index"));
            }
            if !dry {
                guard.prepare(bytes)?;
                if let Some(time) = r.modified {
                    guard.set_modified(time)?;
                }
            }
        }
        Ok(Self {
            guard,
            present: r.prior.is_some(),
            common: c.into(),
            prior_layout: r.layout,
            post_layout,
            snapshot: Snapshot {
                file,
                reference,
                pin: r.pin,
            },
            _lists: lists,
            _gate: gate,
        })
    }
    pub(crate) fn publish(mut self, p: &Path) -> WtResult<()> {
        restore_layout(&self.common, &self.prior_layout)?;
        if let Err(e) = self.guard.publish(self.present) {
            restore_layout(&self.common, &self.post_layout)?;
            return Err(e);
        }
        self.snapshot.retire(p);
        Ok(())
    }
}
