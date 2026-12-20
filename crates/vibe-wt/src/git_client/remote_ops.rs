#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::{
    family::{self, FamilyStore},
    git::{
        audit::{is_preview, without_preview_writes},
        remote_exec::{RemoteExecOptions, run_git_remote},
    },
    ops_journal::{backup_refs, writers},
};
use std::collections::{BTreeMap, BTreeSet};

/// Fetch a named or configured remote; prune stale branches by default.
/// ```
/// assert!(vibe_wt::git_client::FetchOptions::default().prune);
/// ```
#[derive(Clone, Debug)]
pub struct FetchOptions {
    pub remote: Option<String>,
    pub prune: bool,
    pub offline: bool,
    pub dry_run: bool,
    pub exec: RemoteExecOptions,
}
impl Default for FetchOptions {
    fn default() -> Self {
        Self {
            remote: None,
            prune: true,
            offline: false,
            dry_run: false,
            exec: Default::default(),
        }
    }
}
/// Tracking changes observed by fetch.
/// ```
/// use vibe_wt::git_client::FetchReport;
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FetchReport {
    pub remote: String,
    pub remote_url: String,
    pub updated_refs: Vec<String>,
    pub remote_observation_refreshed: bool,
    pub dry_run: bool,
}

pub(super) fn remote_operation<T>(
    path: &Path,
    verb: &str,
    dry: bool,
    offline: bool,
    run: impl FnOnce() -> WtResult<T>,
) -> WtResult<T> {
    if dry {
        return without_preview_writes(run);
    }
    if offline || is_preview() {
        return Err(WtError::SafetyGate {
            gate: if offline {
                "offline"
            } else {
                "preview-no-network"
            }
            .into(),
            path: path.to_owned(),
            reason: format!("{verb} requires network access"),
        });
    }
    run()
}
pub(super) fn remote_name(
    r: &RepoContext,
    p: &Path,
    branch: Option<&str>,
    explicit: Option<&str>,
) -> WtResult<(String, String)> {
    let name = match (explicit, branch) {
        (Some(n), _) => n.to_owned(),
        (None, Some(b)) => optional_git(r, p, &["config", "--get", &format!("branch.{b}.remote")])?
            .unwrap_or_else(|| "origin".into()),
        _ => "origin".into(),
    };
    if name.trim().is_empty()
        || name.starts_with('-')
        || !r.git_checked(p, &["remote"])?.lines().any(|n| n == name)
    {
        return Err(invalid("unknown remote"));
    }
    let url = r.git_checked(p, &["remote", "get-url", "--all", &name])?;
    if url.is_empty() || url.lines().count() != 1 {
        return Err(invalid("expected one fetch URL"));
    }
    Ok((name, url))
}
pub(super) fn refresh(r: &RepoContext) -> WtResult<()> {
    family::reconcile(&FamilyStore::new(&r.git_common_dir))?;
    Ok(())
}
pub(super) fn network(
    r: &RepoContext,
    p: &Path,
    args: &[&str],
    opts: &RemoteExecOptions,
) -> WtResult<()> {
    let out = run_git_remote(p, args, opts, Some(&r.audit))?;
    if out.success {
        Ok(())
    } else {
        Err(WtError::Git {
            args: args.join(" "),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            code: out.status_code,
        })
    }
}
fn refs(r: &RepoContext, p: &Path, name: &str) -> WtResult<BTreeMap<String, String>> {
    Ok(r.git_checked(
        p,
        &[
            "for-each-ref",
            "--format=%(refname) %(objectname)",
            &format!("refs/remotes/{name}/"),
        ],
    )?
    .lines()
    .filter_map(|s| s.split_once(' '))
    .map(|(k, v)| (k.into(), v.into()))
    .collect())
}
/// Fetch and immediately reconcile the family remote cache.
/// ```
/// use vibe_wt::git_client::fetch_remote;
/// ```
pub fn fetch_remote(path: &Path, o: &FetchOptions) -> WtResult<FetchReport> {
    remote_operation(path, "fetch", o.dry_run, o.offline, || {
        let r = &RepoContext::discover(path)?;
        let p = &root(r)?;
        let b = optional_git(r, p, &["symbolic-ref", "--short", "-q", "HEAD"])?;
        let (remote, remote_url) = remote_name(r, p, b.as_deref(), o.remote.as_deref())?;
        let mut updated_refs = vec![];
        if !o.dry_run {
            let before = refs(r, p, &remote)?;
            let mut args = vec!["fetch", "--no-recurse-submodules"];
            if o.prune {
                args.push("--prune");
            }
            args.extend(["--", &remote]);
            network(r, p, &args, &o.exec)?;
            let after = refs(r, p, &remote)?;
            refresh(r)?;
            updated_refs = before
                .keys()
                .chain(after.keys())
                .filter(|k| before.get(*k) != after.get(*k))
                .cloned()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
        }
        Ok(FetchReport {
            remote,
            remote_url,
            updated_refs,
            remote_observation_refreshed: !o.dry_run,
            dry_run: o.dry_run,
        })
    })
}
/// One commit reachable locally but absent from the observed destination.
/// ```
/// use vibe_wt::git_client::OutgoingCommit;
/// ```
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OutgoingCommit {
    pub oid: String,
    pub short_oid: String,
    pub subject: String,
    pub author_name: String,
    pub author_timestamp: i64,
}
/// Optional destination selection for local inspection.
/// ```
/// let _ = vibe_wt::git_client::PushPreviewOptions::default();
/// ```
#[derive(Clone, Debug, Default)]
pub struct PushPreviewOptions {
    pub remote: Option<String>,
}
/// Local evidence for a reviewed publication.
/// ```
/// use vibe_wt::git_client::PushPreview;
/// ```
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PushPreview {
    pub branch: String,
    pub remote: String,
    pub remote_url: String,
    pub tracking_ref: String,
    pub local_oid: String,
    pub expected_remote_oid: Option<String>,
    pub outgoing_commits: Vec<OutgoingCommit>,
    pub ahead: usize,
    pub behind: usize,
    pub needs_force_with_lease: bool,
    pub needs_upstream: bool,
}

/// Inspect outgoing history using only locally observed refs.
/// ```
/// use vibe_wt::git_client::preview_push;
/// ```
pub fn preview_push(path: &Path, o: &PushPreviewOptions) -> WtResult<PushPreview> {
    without_preview_writes(|| {
        let r = &RepoContext::discover(path)?;
        let p = &root(r)?;
        let full =
            history_ops::attachment(r, p)?.ok_or_else(|| invalid("attached branch required"))?;
        let branch = full
            .strip_prefix("refs/heads/")
            .ok_or_else(|| invalid("invalid branch"))?
            .to_owned();
        let local_oid = commit_diff::commit_oid(r, p, "HEAD")?;
        let (remote, remote_url) = remote_name(r, p, Some(&branch), o.remote.as_deref())?;
        let mirror = r.git(
            p,
            &[
                "config",
                "--bool",
                "--get",
                &format!("remote.{remote}.mirror"),
            ],
        )?;
        if !(mirror.status_code == Some(1) || mirror.success && mirror.stdout_trimmed() == "false")
            || r.git_checked(p, &["remote", "get-url", "--push", "--all", &remote])? != remote_url
        {
            return Err(invalid(
                "push requires matching single URLs and a non-mirror remote",
            ));
        }
        let tracking_ref = format!("refs/remotes/{remote}/{branch}");
        r.git_checked(p, &["check-ref-format", &tracking_ref])?;
        let mut expected_remote_oid =
            optional_git(r, p, &["show-ref", "--verify", "--hash", &tracking_ref])?;
        if expected_remote_oid.is_none() {
            expected_remote_oid = FamilyStore::new(&r.git_common_dir)
                .read()?
                .branches
                .values()
                .filter_map(|b| b.remote_cache.as_ref())
                .find(|c| c.tracking_ref.as_ref() == Some(&tracking_ref))
                .and_then(|c| c.remote_oid.clone());
        }
        let count = |range: &str| {
            r.git_checked(p, &["rev-list", "--count", range])?
                .parse::<usize>()
                .map_err(invalid)
        };
        let (range, behind) = if let Some(old) = &expected_remote_oid {
            if !valid_oid(old) {
                return Err(invalid("invalid remote observation"));
            }
            (
                format!("{old}..{local_oid}"),
                count(&format!("{local_oid}..{old}"))?,
            )
        } else {
            (local_oid.clone(), 0)
        };
        let ahead = count(&range)?;
        let mut args = vec!["log", "--format=%H%x00%h%x00%s%x00%an%x00%at"];
        if expected_remote_oid.is_none() {
            args.push("-200");
        }
        args.push(&range);
        let mut outgoing_commits = vec![];
        for row in r.git_checked(p, &args)?.lines() {
            let fields: Vec<_> = row.split('\0').collect();
            let [oid, short, subject, author, time] = fields.as_slice() else {
                return Err(invalid("invalid log record"));
            };
            outgoing_commits.push(OutgoingCommit {
                oid: oid.to_string(),
                short_oid: short.to_string(),
                subject: subject.to_string(),
                author_name: author.to_string(),
                author_timestamp: time.parse().map_err(invalid)?,
            });
        }
        let needs_upstream = optional_git(
            r,
            p,
            &["config", "--get", &format!("branch.{branch}.remote")],
        )?
        .as_ref()
            != Some(&remote)
            || optional_git(
                r,
                p,
                &["config", "--get", &format!("branch.{branch}.merge")],
            )? != Some(full);
        Ok(PushPreview {
            branch,
            remote,
            remote_url,
            tracking_ref,
            local_oid,
            expected_remote_oid,
            outgoing_commits,
            ahead,
            behind,
            needs_force_with_lease: behind > 0,
            needs_upstream,
        })
    })
}
fn valid_oid(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
/// Reviewed source and optional explicit destination lease.
/// ```
/// assert!(!vibe_wt::git_client::PushRemoteOptions::default().force_with_lease);
/// ```
#[derive(Clone, Debug, Default)]
pub struct PushRemoteOptions {
    pub remote: Option<String>,
    pub force_with_lease: bool,
    pub expected_remote_oid: Option<String>,
    pub expected_branch: Option<String>,
    pub expected_local_oid: Option<String>,
    pub set_upstream: bool,
    pub offline: bool,
    pub dry_run: bool,
    pub exec: RemoteExecOptions,
}
/// Publication result and the exact local preview used.
/// ```
/// use vibe_wt::git_client::PushReport;
/// ```
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PushReport {
    pub branch: String,
    pub remote: String,
    pub tracking_ref: String,
    pub before_remote_oid: Option<String>,
    pub pushed_oid: String,
    pub forced_with_lease: bool,
    pub outgoing_count: usize,
    pub remote_observation_refreshed: bool,
    pub dry_run: bool,
    pub preview: PushPreview,
}
/// Publish only the validated commit; never retry a rejected lease.
/// ```
/// use vibe_wt::git_client::push_remote;
/// ```
pub fn push_remote(path: &Path, o: &PushRemoteOptions) -> WtResult<PushReport> {
    remote_operation(path, "push", o.dry_run, o.offline, || {
        let r = &RepoContext::discover(path)?;
        let p = &root(r)?;
        let c = &r.git_common_dir;
        let _lease = (!o.dry_run)
            .then(|| crate::lease::acquire_mutation_lease_guard(c, p, "retry push"))
            .transpose()?;
        let preview = preview_push(
            p,
            &PushPreviewOptions {
                remote: o.remote.clone(),
            },
        )?;
        let mut old = preview.expected_remote_oid.clone();
        if !o.dry_run {
            let b = &preview.branch;
            let head = &preview.local_oid;
            let name = &preview.remote;
            if o.expected_branch.as_ref().is_some_and(|s| s != b)
                || o.expected_local_oid.as_ref().is_some_and(|s| s != head)
            {
                return Err(invalid("reviewed branch or commit changed"));
            }
            let dest = format!("refs/heads/{b}");
            let source = format!("{head}:{dest}");
            let mut args = vec![
                "-c",
                "push.followTags=false",
                "push",
                "--no-follow-tags",
                "--recurse-submodules=no",
            ];
            let lease;
            if o.force_with_lease {
                old = o.expected_remote_oid.clone().or(old);
                let expected = old
                    .as_deref()
                    .filter(|s| valid_oid(s))
                    .ok_or_else(|| invalid("explicit observed OID required for lease"))?;
                lease = format!("--force-with-lease={dest}:{expected}");
                args.push(&lease);
            } else if preview.behind > 0 {
                return Err(invalid("non-fast-forward push refused"));
            }
            args.extend(["--", name, &source]);
            let _scope = writers::InFlightBackupScope::enter(c)?;
            let saved = old.as_ref().unwrap_or(head);
            let backup = backup_refs::create_unified_backup_ref_at_common(c, b, saved)?;
            if let Err(e) = network(r, p, &args, &o.exec) {
                if let WtError::Git {
                    stderr,
                    code: Some(_),
                    ..
                } = &e
                    && stderr.lines().any(|l| {
                        l.trim_start().starts_with('!')
                            && (l.contains("[rejected]") || l.contains("[remote rejected]"))
                    })
                    && !["disconnect", "EOF", "hung up", "timed out"]
                        .iter()
                        .any(|s| stderr.contains(s))
                {
                    r.git_checked(p, &["update-ref", "-d", &backup, saved])?;
                    return Err(e);
                }
                return Err(invalid(format!(
                    "{e}; result uncertain, reconcile with vwt fetch before retrying; retained {backup}"
                )));
            }
            record_tip(c, head)?;
            if o.set_upstream || preview.needs_upstream {
                for (key, value) in [("remote", name), ("merge", &dest)] {
                    r.git_checked(p, &["config", &format!("branch.{b}.{key}"), value])?;
                }
            }
            r.git_checked(p, &["update-ref", &preview.tracking_ref, head])?;
            refresh(r)?;
            writers::record_publish_journal(c, p, b, old.as_deref(), head, dest, backup)?;
        }
        Ok(PushReport {
            branch: preview.branch.clone(),
            remote: preview.remote.clone(),
            tracking_ref: preview.tracking_ref.clone(),
            before_remote_oid: old,
            pushed_oid: preview.local_oid.clone(),
            forced_with_lease: o.force_with_lease,
            outgoing_count: preview.ahead,
            remote_observation_refreshed: !o.dry_run,
            dry_run: o.dry_run,
            preview,
        })
    })
}

pub(super) fn pushed_tips(c: &Path) -> WtResult<Vec<String>> {
    let tips: Vec<String> =
        crate::ops_promote::journal::load(&c.join("vwt/pushed-tips.json"))?.unwrap_or_default();
    if tips.iter().any(|tip| !valid_oid(tip)) {
        return Err(invalid("invalid pushed tip"));
    }
    Ok(tips)
}
fn record_tip(c: &Path, head: &str) -> WtResult<()> {
    use crate::ops_promote::journal;
    let _lock = journal::lock(&c.join("vwt/pushed-tips.lock"))?;
    let mut tips = pushed_tips(c)?;
    if !tips.iter().any(|t| t == head) {
        tips.push(head.into());
        journal::json(&c.join("vwt/pushed-tips.json"), &tips)?;
    }
    Ok(())
}
