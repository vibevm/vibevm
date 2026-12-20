#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use super::*;
#[derive(Serialize)]
pub(super) struct CommitFamilySnapshot {
    prior_head_cursor: Vec<(String, Option<crate::family::HeadCursor>)>,
    prior_child_confidences: Vec<(String, crate::family::ForkConfidence)>,
}
impl CommitFamilySnapshot {
    pub(super) fn capture(common: &Path, root: &Path, children: &[String]) -> WtResult<Self> {
        let d = crate::family::FamilyStore::new(common).read()?;
        Ok(Self {
            prior_head_cursor: d
                .places
                .values()
                .filter(|p| Path::new(&p.path) == root)
                .map(|p| (p.id.clone(), p.head_cursor.clone()))
                .collect(),
            prior_child_confidences: d
                .branches
                .values()
                .filter(|b| children.contains(&b.full_ref))
                .map(|b| (b.full_ref.clone(), b.fork_confidence.clone()))
                .collect(),
        })
    }
    pub(super) fn publish(&self, common: &Path, oid: &str, branch: Option<&str>) -> WtResult<()> {
        self.change(common, Some((oid, branch)))
    }
    pub(super) fn change(&self, common: &Path, next: Option<(&str, Option<&str>)>) -> WtResult<()> {
        if self.prior_head_cursor.is_empty() && self.prior_child_confidences.is_empty() {
            return Ok(());
        }
        crate::family::FamilyStore::new(common).change(|d| {
            for (id, prior) in &self.prior_head_cursor {
                let p = d
                    .places
                    .get_mut(id)
                    .ok_or_else(|| commit_op::commit_error("family place disappeared"))?;
                p.head_cursor = match next {
                    Some((oid, branch)) => Some(crate::family::HeadCursor {
                        head_oid: Some(oid.into()),
                        attached_branch: branch
                            .map(|b| crate::family::display_branch_name(b).to_owned()),
                        reflog_tip_entry: None,
                    }),
                    None => prior.clone(),
                };
            }
            for (id, prior) in &self.prior_child_confidences {
                let b = d
                    .branches
                    .get_mut(id)
                    .ok_or_else(|| commit_op::commit_error("family child disappeared"))?;
                b.fork_confidence = if next.is_some() {
                    crate::family::ForkConfidence::Rewritten
                } else {
                    prior.clone()
                };
            }
            Ok(())
        })?;
        Ok(())
    }
}
// All callers still own the real index lock: neither it nor the prior index has
// been renamed on the error path. Restoration is therefore already exact.
#[allow(clippy::too_many_arguments)]
pub(super) fn compensate_commit(
    repo: &RepoContext,
    p: &Path,
    op_id: &str,
    amended: bool,
    branch: Option<&str>,
    old: Option<&str>,
    new: &str,
    backup: &Option<String>,
    prior_index: &Option<Vec<u8>>,
    prepared_index: &Option<Vec<u8>>,
    family: &CommitFamilySnapshot,
    fp: CommitExtFailpoint,
    error: WtError,
) -> WtError {
    use crate::ops_journal::{
        backup_refs::create_unified_backup_ref_at_common, retire_compensated_entry,
    };
    use commit_op::{command, commit_error};
    let common = &repo.git_common_dir;
    let mut failures = vec![];
    if let Err(e) = retire_compensated_entry(common, op_id) {
        failures.push(format!("journal retirement: {e}"));
    }
    if fp == CommitExtFailpoint::AfterJournalAndFailCompensation {
        failures.push("injected family restoration failure".into());
    } else if let Err(e) = family.change(common, None) {
        failures.push(format!("family restoration: {e}"));
    }
    let reference = branch.unwrap_or("HEAD");
    let rollback = if let Some(old) = old {
        command(p, None, &["update-ref", reference, old, new])
    } else {
        command(p, None, &["update-ref", "-d", reference, new])
    };
    if let Err(e) = rollback {
        failures.push(format!("ref CAS restoration: {e}"));
    }
    if failures.is_empty() {
        if let Some(b) = backup {
            if let Err(e) = command(p, None, &["update-ref", "-d", b]) {
                return commit_error(format!("{error}; compensated, backup retained: {e}"));
            }
        }
        return commit_error(format!(
            "{error}; HEAD, family, journal and index compensated"
        ));
    }
    let mut refs: Vec<String> = backup.iter().cloned().collect();
    let mut ref_errors = vec![];
    for oid in old.into_iter().chain(std::iter::once(new)) {
        match create_unified_backup_ref_at_common(common, reference, oid) {
            Ok(r) => refs.push(r),
            Err(e) => ref_errors.push(e.to_string()),
        }
    }
    let hex = |b: &Option<Vec<u8>>| {
        b.as_ref()
            .map(|b| b.iter().map(|v| format!("{v:02x}")).collect::<String>())
    };
    let path = common
        .join("vwt/recovery")
        .join(format!("commit-{op_id}.json"));
    let bundle = serde_json::json!({"op_id": op_id, "amended": amended, "branch": branch, "worktree_path": p, "old_head_oid": old, "new_head_oid": new, "backup_refs": refs, "recovery_ref_errors": ref_errors, "prior_index_present": prior_index.is_some(), "prior_index_hex": hex(prior_index), "prepared_index_hex": hex(prepared_index), "prior_head_cursor": family.prior_head_cursor, "prior_child_confidences": family.prior_child_confidences, "failed_compensation_steps": failures});
    let save = || {
        crate::ops_promote::journal::dir(&common.join("vwt"))?;
        crate::ops_promote::journal::dir(&common.join("vwt/recovery"))?;
        crate::ops_promote::journal::json(&path, &bundle)
    };
    let persistence = match save() {
        Ok(()) => "persisted".into(),
        Err(e) => format!("PERSISTENCE FAILED: {e}"),
    };
    WtError::InvalidInput {
        field: "commit_recovery_required".into(),
        reason: format!(
            "{error}; old_head={old:?}, new_head={new}, ref={reference}, backup_refs={refs:?}; recovery bundle {} ({persistence}); {failures:?}",
            path.display()
        ),
    }
}

use commit_op::{command, commit_error as bad, text};
// Object writes from every nested plumbing command stay in the preview ODB.
thread_local! {static PREVIEW:std::cell::RefCell<Option<(PathBuf,PathBuf)>>=const{std::cell::RefCell::new(None)};}
pub(super) struct PreviewObjects;
impl PreviewObjects {
    pub fn enter(common: &Path, temp: &Path) -> WtResult<Self> {
        let odb = temp.join("objects");
        std::fs::create_dir(&odb).map_err(|e| WtError::io(&odb, e))?;
        PREVIEW.set(Some((odb, common.join("objects"))));
        Ok(Self)
    }
}
impl Drop for PreviewObjects {
    fn drop(&mut self) {
        PREVIEW.set(None);
    }
}
pub(super) fn odb() -> Option<(PathBuf, PathBuf)> {
    PREVIEW.with_borrow(Clone::clone)
}

pub(super) fn create_candidate(
    p: &Path,
    idx: &Path,
    opts: &SelectiveCommitOptions,
    old: Option<&str>,
    tree: &str,
    log: &mut String,
) -> WtResult<String> {
    let file = idx.with_file_name("COMMIT_EDITMSG");
    std::fs::write(&file, &opts.message).map_err(|e| WtError::io(&file, e))?;
    let path = file.to_str().ok_or_else(|| bad("non UTF8 temp file"))?;
    if opts.run_hooks {
        for (name, args) in [
            ("pre-commit", vec![]),
            ("prepare-commit-msg", vec![path, "message"]),
            ("commit-msg", vec![path]),
        ] {
            let mut cmd = vec!["hook", "run", "--ignore-missing", name, "--"];
            cmd.extend(args);
            let result = input(p, idx, &cmd, &[])?;
            log.push_str(&String::from_utf8_lossy(&result.stdout));
            log.push_str(&String::from_utf8_lossy(&result.stderr));
            if !result.status.success() {
                return Err(bad(format!("{name} hook failed: {log}")));
            }
            if staging_op::tree(p, idx)? != tree {
                return Err(bad(format!(
                    "{name} hook modified the candidate index; reselect changes"
                )));
            }
        }
    }
    let raw = std::fs::read(&file).map_err(|e| WtError::io(&file, e))?;
    let msg = input(p, idx, &["stripspace"], &raw)?;
    if !msg.status.success() || msg.stdout.is_empty() {
        return Err(bad("empty or invalid commit message"));
    }
    let parents = if opts.amend {
        text(command(
            p,
            None,
            &[
                "show",
                "-s",
                "--format=%P",
                old.ok_or_else(|| bad("missing HEAD"))?,
            ],
        )?)?
    } else {
        old.unwrap_or_default().into()
    };
    let mut args = vec!["commit-tree", tree];
    for parent in parents.split_whitespace() {
        args.extend(["-p", parent])
    }
    let sign = crate::run_git(p, &["config", "--bool", "commit.gpgSign"], &[], None)?;
    if sign.success && sign.stdout_trimmed() == "true" {
        args.push("-S")
    } else if !sign.success && sign.status_code != Some(1) {
        return Err(bad("invalid signing configuration"));
    }
    let result = input_author(p, idx, &args, &msg.stdout, old.filter(|_| opts.amend))?;
    if !result.status.success() {
        return Err(bad(String::from_utf8_lossy(&result.stderr)));
    }
    text(result.stdout)
}

use commit_op::commit_error;
use std::{
    io::Write,
    process::{Command, Stdio},
};
// The writer runs alongside wait_with_output's concurrent stdout/stderr drains.
pub(super) fn input(
    p: &Path,
    index: &Path,
    args: &[&str],
    bytes: &[u8],
) -> WtResult<std::process::Output> {
    input_author(p, index, args, bytes, None)
}
pub(super) fn input_author(
    p: &Path,
    index: &Path,
    args: &[&str],
    bytes: &[u8],
    author: Option<&str>,
) -> WtResult<std::process::Output> {
    let mut cmd = Command::new("git");
    for var in crate::git::INHERITED_GIT_PATH_VARS {
        cmd.env_remove(var);
    }
    if let Some((dir, alt)) = odb() {
        cmd.env("GIT_OBJECT_DIRECTORY", dir)
            .env("GIT_ALTERNATE_OBJECT_DIRECTORIES", alt);
    }
    if let Some(oid) = author {
        let identity = text(command(
            p,
            None,
            &["show", "-s", "--format=%an%x00%ae%x00%aI", oid],
        )?)?;
        for (key, value) in ["GIT_AUTHOR_NAME", "GIT_AUTHOR_EMAIL", "GIT_AUTHOR_DATE"]
            .into_iter()
            .zip(identity.split(char::from(0)))
        {
            cmd.env(key, value);
        }
    }
    cmd.current_dir(p)
        .env("GIT_INDEX_FILE", index)
        .env("GIT_TERMINAL_PROMPT", "0")
        .arg("--literal-pathspecs");
    for (key, fallback) in [("user.name", "vwt"), ("user.email", "vwt@localhost")] {
        let out = crate::run_git(p, &["config", "--get", key], &[], None)?;
        if out.status_code == Some(1) {
            cmd.args(["-c", &format!("{key}={fallback}")]);
        } else if !out.success {
            return Err(commit_error(String::from_utf8_lossy(&out.stderr)));
        }
    }
    let mut child = cmd
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| WtError::io(p, e))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| commit_error("missing stdin"))?;
    std::thread::scope(|s| {
        let writer = s.spawn(move || stdin.write_all(bytes));
        let output = child.wait_with_output().map_err(|e| WtError::io(p, e))?;
        let written = writer
            .join()
            .map_err(|_| commit_error("stdin writer panicked"))?;
        if output.status.success() {
            written.map_err(|e| WtError::io(p, e))?;
        }
        Ok(output)
    })
}
