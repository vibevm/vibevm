specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use super::{git, invalid, optional_git};
use crate::{RepoContext, WtResult};
use serde::Serialize;
use std::{
    path::Path,
    process::{Command, Stdio},
};
/// TagEntry for local Git inspection and operations.
/// ```
/// let _: Option<vibe_wt::git_client::TagEntry> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TagEntry {
    pub name: String,
    pub target_oid: String,
    pub object_oid: String,
    pub annotated: bool,
    pub tagger: Option<String>,
    pub timestamp: Option<i64>,
    pub message: Option<String>,
}
/// TagCreateOptions for local Git inspection and operations.
/// ```
/// let _: Option<vibe_wt::git_client::TagCreateOptions> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TagCreateOptions {
    pub name: String,
    pub target: Option<String>,
    pub message: Option<String>,
    pub dry_run: bool,
}
/// TagOpReport for local Git inspection and operations.
/// ```
/// let _: Option<vibe_wt::git_client::TagOpReport> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TagOpReport {
    pub name: String,
    pub target_oid: String,
    pub annotated: bool,
    pub backup_ref: Option<String>,
    pub op_id: Option<String>,
    pub dry_run: bool,
}
use crate::{
    git::audit::without_preview_writes,
    lease,
    ops_journal::{self, GitClientUndoPayload as Payload},
};
use std::{io::Write, path::PathBuf};
pub(super) fn target_dir(repo: &RepoContext) -> PathBuf {
    crate::git::canonicalize_with_parents(
        repo.worktree_root
            .as_deref()
            .unwrap_or(&repo.git_common_dir),
    )
}
/// Local tags sorted by creator date (newest first).
/// ```
/// let _ = vibe_wt::git_client::list_tags;
/// ```
pub fn list_tags(root: &Path) -> WtResult<Vec<TagEntry>> {
    without_preview_writes(|| {
        let repo = RepoContext::discover(root)?;
        let root = &target_dir(&repo);
        let raw = git(
            &repo,
            root,
            &[
                "for-each-ref",
                "--sort=-creatordate",
                "--format=%(refname:strip=2)%00%(objecttype)%00%(objectname)%00%(*objectname)%00%(taggername)%00%(taggerdate:unix)%00%(contents)%00",
                "refs/tags",
            ],
        )?;
        let text = String::from_utf8_lossy(&raw);
        let mut fields = text.split('\0');
        let mut tags = vec![];
        while let Some(name) = fields.next() {
            let name = name.trim_start_matches(['\r', '\n']);
            if name.is_empty() {
                break;
            }
            let mut field = || fields.next().ok_or_else(|| invalid("missing tag metadata"));
            let annotated = field()? == "tag";
            let obj = field()?;
            let peeled = field()?;
            let who = field()?;
            let time = field()?;
            let msg = field()?;
            tags.push(TagEntry {
                name: name.into(),
                target_oid: if annotated { peeled } else { obj }.into(),
                object_oid: obj.into(),
                annotated,
                tagger: annotated.then(|| who.into()),
                timestamp: time.parse().ok(),
                message: annotated.then(|| msg.trim_end().into()),
            });
        }
        Ok(tags)
    })
}
pub(crate) fn tag_state(
    repo: &RepoContext,
    root: &Path,
    name: &str,
    reference: &str,
) -> WtResult<Option<String>> {
    if name.is_empty()
        || name.starts_with('-')
        || name.chars().any(char::is_control)
        || reference != format!("refs/tags/{name}")
    {
        return Err(invalid("invalid tag name"));
    }
    git(repo, root, &["check-ref-format", reference])?;
    let sym = repo.git(
        root,
        &["--no-optional-locks", "symbolic-ref", "-q", reference],
    )?;
    if sym.status_code != Some(1) {
        return Err(invalid("refusing symbolic or unreadable tag"));
    }
    let out = repo.git(
        root,
        &[
            "--no-optional-locks",
            "rev-parse",
            "--verify",
            "--quiet",
            reference,
        ],
    )?;
    match out.status_code {
        Some(1) => Ok(None),
        Some(0) => Ok(Some(out.stdout_trimmed())),
        _ => Err(invalid(String::from_utf8_lossy(&out.stderr))),
    }
}
fn mktag(repo: &RepoContext, root: &Path, name: &str, target: &str, msg: &str) -> WtResult<String> {
    let ident = optional_git(repo, root, &["var", "GIT_AUTHOR_IDENT"])?.unwrap_or_else(|| {
        format!(
            "vwt <vwt@localhost> {} +0000",
            chrono::Utc::now().timestamp()
        )
    });
    let mut cmd = Command::new("git");
    for k in crate::git::INHERITED_GIT_PATH_VARS {
        cmd.env_remove(k);
    }
    let mut child = cmd
        .current_dir(root)
        .arg("mktag")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(invalid)?;
    let written = child
        .stdin
        .take()
        .ok_or_else(|| invalid("missing mktag pipe"))
        .and_then(|mut pipe| {
            writeln!(
                pipe,
                "object {target}\ntype commit\ntag {name}\ntagger {ident}\n\n{msg}"
            )
            .map_err(invalid)
        });
    let out = child.wait_with_output().map_err(invalid)?;
    if !out.status.success() {
        return Err(invalid(String::from_utf8_lossy(&out.stderr)));
    }
    written?;
    let oid = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if oid.len() != 40 || !oid.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(invalid("invalid mktag result"));
    }
    Ok(oid)
}
/// Publish a local tag only if absent.
/// ```
/// let _ = vibe_wt::git_client::create_tag;
/// ```
pub fn create_tag(root: &Path, opts: &TagCreateOptions) -> WtResult<TagOpReport> {
    mutate(root, &opts.name, Some(opts), opts.dry_run)
}
/// Delete a local tag while retaining its exact object for undo.
/// ```
/// let _ = vibe_wt::git_client::delete_tag;
/// ```
pub fn delete_tag(root: &Path, name: &str, dry_run: bool) -> WtResult<TagOpReport> {
    mutate(root, name, None, dry_run)
}
fn mutate(
    root: &Path,
    name: &str,
    create: Option<&TagCreateOptions>,
    dry_run: bool,
) -> WtResult<TagOpReport> {
    let run = || {
        let repo = RepoContext::discover(root)?;
        let root = &target_dir(&repo);
        let c = &repo.git_common_dir;
        let remedy = if create.is_some() {
            "retry tag create"
        } else {
            "retry tag delete"
        };
        let _guard = if dry_run {
            lease::ensure_unleased_strict_readonly(c, root, remedy)?;
            None
        } else {
            Some(lease::acquire_mutation_lease_guard(c, root, remedy)?)
        };
        let reference = format!("refs/tags/{name}");
        let current = tag_state(&repo, root, name, &reference)?;
        let (target_oid, annotated) = if let Some(opts) = create {
            if current.is_some() {
                return Err(invalid("tag already exists"));
            }
            (
                super::resolve_commit_ref(root, opts.target.as_deref().unwrap_or("HEAD"))?,
                opts.message.is_some(),
            )
        } else {
            let obj = current.as_ref().ok_or_else(|| invalid("tag not found"))?;
            let target = super::resolve_commit_ref(root, obj)?;
            let annotated = obj != &target;
            (target, annotated)
        };
        let mut report = TagOpReport {
            name: name.into(),
            target_oid,
            annotated,
            backup_ref: None,
            op_id: None,
            dry_run,
        };
        if dry_run {
            return Ok(report);
        }
        let id = ops_journal::next_op_id();
        let short = &report.target_oid[..7];
        let (oid, payload, summary) = if let Some(opts) = create {
            let oid = match &opts.message {
                None => report.target_oid.clone(),
                Some(msg) => mktag(&repo, root, name, &report.target_oid, msg)?,
            };
            git(
                &repo,
                root,
                &["update-ref", "--no-deref", &reference, &oid, ""],
            )?;
            let payload = Payload::TagCreate {
                name: name.into(),
                ref_name: reference.clone(),
                target_oid: oid.clone(),
                worktree_path: root.clone(),
            };
            (oid, payload, format!("created tag {name} at {short}"))
        } else {
            let oid = current.ok_or_else(|| invalid("missing tag object"))?;
            let label = name.replace(|c: char| !c.is_ascii_alphanumeric(), "-");
            let backup_ref = ops_journal::backup_refs::create_unified_backup_ref_at_common(
                c,
                &format!("tag-{label}"),
                &oid,
            )?;
            report.backup_ref = Some(backup_ref.clone());
            git(
                &repo,
                root,
                &["update-ref", "--no-deref", "-d", &reference, &oid],
            )?;
            let payload = Payload::TagDelete {
                name: name.into(),
                ref_name: reference.clone(),
                object_oid: oid.clone(),
                worktree_path: root.clone(),
                backup_ref,
            };
            (oid, payload, format!("deleted tag {name} ({short})"))
        };
        let journal = (|| {
            #[cfg(test)]
            fault(root, false)?;
            ops_journal::record_git_client_journal(c, id.clone(), payload, summary)?;
            #[cfg(test)]
            fault(root, true)?;
            Ok::<_, crate::WtError>(())
        })();
        if let Err(e) = journal {
            let retired = ops_journal::retire_compensated_entry(c, &id);
            let compensation = tag_state(&repo, root, name, &reference).and_then(|_| {
                if create.is_some() {
                    git(
                        &repo,
                        root,
                        &["update-ref", "--no-deref", "-d", &reference, &oid],
                    )
                } else {
                    git(
                        &repo,
                        root,
                        &["update-ref", "--no-deref", &reference, &oid, ""],
                    )
                }
            });
            let mut reason = format!("tag journal failed: {e}");
            if let Err(err) = retired {
                reason.push_str(&format!("; journal retirement failed: {err}"));
            }
            if let Err(err) = compensation {
                reason.push_str(&format!("; compensation refused: {err}"));
                if let Some(b) = report.backup_ref {
                    reason.push_str(&format!("; backup: {b}"));
                }
            }
            return Err(invalid(reason));
        }
        report.op_id = Some(id);
        Ok(report)
    };
    if dry_run {
        without_preview_writes(run)
    } else {
        run()
    }
}
#[cfg(test)]
thread_local! {static FAILURE:std::cell::Cell<Option<(bool,bool)>>=const{std::cell::Cell::new(None)};}
#[cfg(test)]
fn fault(root: &Path, persisted: bool) -> WtResult<()> {
    if let Some((after, replace)) = FAILURE.get()
        && after == persisted
    {
        FAILURE.set(None);
        if replace {
            let repo = RepoContext::discover(root)?;
            git(
                &repo,
                root,
                &["tag", "-f", "-a", "test", "-m", "replacement"],
            )?;
        }
        return Err(invalid("injected journal failure"));
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn exercise(delete: bool, replace: bool) {
        for after in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let run = |args: &[&str]| {
                let out = Command::new("git")
                    .current_dir(root)
                    .args(args)
                    .output()
                    .unwrap();
                assert!(out.status.success(), "{:?}", out);
                String::from_utf8(out.stdout).unwrap().trim().to_owned()
            };
            run(&["init"]);
            run(&["config", "user.name", "Tester"]);
            run(&["config", "user.email", "tester@example.org"]);
            run(&["commit", "--allow-empty", "-m", "base"]);
            let original = if delete {
                run(&["tag", "-a", "test", "-m", "original"]);
                run(&["rev-parse", "refs/tags/test"])
            } else {
                String::new()
            };
            FAILURE.set(Some((after, replace)));
            let result = if delete {
                delete_tag(root, "test", false)
            } else {
                create_tag(
                    root,
                    &TagCreateOptions {
                        name: "test".into(),
                        target: None,
                        message: Some("original".into()),
                        dry_run: false,
                    },
                )
            };
            let error = result.unwrap_err().to_string();
            assert!(error.contains("injected journal failure"), "{error}");
            assert!(
                ops_journal::list_entries(&root.join(".git"))
                    .unwrap()
                    .is_empty()
            );
            let tags = list_tags(root).unwrap();
            if replace {
                assert_eq!(tags[0].message.as_deref(), Some("replacement"));
                assert_eq!(tags[0].target_oid, run(&["rev-parse", "HEAD"]));
                assert!(error.contains("compensation refused"));
                if delete {
                    let backup = run(&["for-each-ref", "--format=%(refname)", "refs/vwt/backup"]);
                    assert!(backup.starts_with("refs/vwt/backup/"));
                    assert!(error.contains(&backup));
                    assert_eq!(run(&["rev-parse", &backup]), original);
                }
            } else if delete {
                assert_eq!(tags[0].object_oid, original);
            } else {
                assert!(tags.is_empty());
            }
        }
    }
    #[test]
    fn failed_create_only_retires_own_object() {
        exercise(false, false)
    }
    #[test]
    fn failed_create_preserves_replacement() {
        exercise(false, true)
    }
    #[test]
    fn failed_delete_restores_exact_object() {
        exercise(true, false)
    }
    #[test]
    fn failed_delete_keeps_backup_and_replacement() {
        exercise(true, true)
    }
}
