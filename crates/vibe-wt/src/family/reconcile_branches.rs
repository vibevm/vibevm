//! Offline ref observations preserve independently recorded branch history.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::*;
use crate::WtResult;
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsStr,
    path::Path,
};

pub(super) fn git(common: &Path, args: &[&str], allow_one: bool) -> WtResult<String> {
    let mut argv = inventory::READONLY_NO_NET_GIT_PREFIX.to_vec();
    argv.extend_from_slice(args);
    let out = crate::run_git(
        common,
        &argv,
        &[("GIT_OPTIONAL_LOCKS", OsStr::new("0"))],
        None,
    )?;
    if !out.success && !(allow_one && out.status_code == Some(1)) {
        return Err(invalid(format!(
            "offline Git query failed: {}",
            String::from_utf8_lossy(&out.stderr)
        )));
    }
    String::from_utf8(out.stdout).map_err(|_| invalid("non-UTF8 Git observation"))
}
pub(super) fn repair_incoming_branch_edges(
    branches: &mut BTreeMap<String, BranchRecord>,
    removed_key: &str,
    replacement_parent: Option<&str>,
    replacement_target: Option<&str>,
) {
    let keys: BTreeSet<_> = branches.keys().cloned().collect();
    for (k, b) in branches {
        if b.logical_parent.as_deref() == Some(removed_key) {
            b.logical_parent = replacement_parent.filter(|r| *r != k).map(str::to_owned);
        }
        if b.merge_target.as_deref() == Some(removed_key) {
            b.merge_target = replacement_target.filter(|r| *r != k).map(str::to_owned);
        }
        for edge in [&mut b.logical_parent, &mut b.merge_target] {
            if edge.as_ref().is_some_and(|r| !keys.contains(r)) {
                *edge = None;
            }
        }
    }
}
pub(super) fn refresh(d: &mut FamilyDocument, common: &Path) -> WtResult<()> {
    let old = d.branches.clone();
    let mut heads = BTreeMap::new();
    for line in git(
        common,
        &[
            "--git-dir=.",
            "for-each-ref",
            "--format=%(refname)\t%(refname:short)\t%(objectname)",
            "refs/heads",
        ],
        false,
    )?
    .lines()
    {
        let fields: Vec<_> = line.split('\t').collect();
        if fields.len() != 3
            || !fields[0].starts_with("refs/heads/")
            || !is_valid_hex_oid(fields[2])
        {
            return Err(invalid("malformed local branch observation"));
        }
        heads.insert(fields[0].to_owned(), fields[2].to_owned());
    }
    let mut remotes = BTreeMap::new();
    for line in git(
        common,
        &[
            "--git-dir=.",
            "for-each-ref",
            "--format=%(refname)\t%(objectname)\t%(symref)",
            "refs/remotes",
        ],
        false,
    )?
    .lines()
    {
        let fields: Vec<_> = line.split('\t').collect();
        if fields.len() != 3 {
            return Err(invalid("malformed remote branch observation"));
        }
        if !fields[2].is_empty() || fields[0].ends_with("/HEAD") {
            continue;
        }
        if !fields[0]
            .strip_prefix("refs/remotes/")
            .and_then(|r| r.split_once('/'))
            .is_some_and(|(r, b)| !r.is_empty() && !b.is_empty())
        {
            continue;
        }
        if !is_valid_hex_oid(fields[1]) {
            return Err(invalid("invalid remote OID"));
        }
        remotes.insert(fields[0].to_owned(), fields[1].to_owned());
    }
    let mut config = BTreeMap::new();
    for line in git(
        common,
        &[
            "--git-dir=.",
            "config",
            "--get-regexp",
            "^branch\\..*\\.(remote|merge)$",
        ],
        true,
    )?
    .lines()
    {
        if let Some((k, v)) = line.split_once(char::is_whitespace) {
            config.insert(k.to_owned(), v.trim().to_owned());
        }
    }
    let mut selected = BTreeMap::new();
    for key in heads.keys() {
        let name = display_branch_name(key);
        let configured = config
            .get(&format!("branch.{name}.remote"))
            .zip(config.get(&format!("branch.{name}.merge")))
            .and_then(|(r, b)| {
                b.strip_prefix("refs/heads/")
                    .filter(|_| r != ".")
                    .map(|b| format!("refs/remotes/{r}/{b}"))
            })
            .filter(|r| remotes.contains_key(r));
        let origin = format!("refs/remotes/origin/{name}");
        let tracking = configured
            .or_else(|| remotes.contains_key(&origin).then_some(origin))
            .or_else(|| {
                remotes
                    .keys()
                    .find(|r| {
                        r.strip_prefix("refs/remotes/")
                            .and_then(|r| r.split_once('/'))
                            .is_some_and(|(_, b)| b == name)
                    })
                    .cloned()
            });
        if let Some(r) = tracking {
            selected.insert(key.clone(), r);
        }
    }
    for (key, oid) in &heads {
        let b = d.branches.entry(key.clone()).or_insert_with(|| {
            BranchRecord::observed(key.clone(), Some(oid.clone()), BranchHome::Shelved, 0)
        });
        b.last_tip = Some(oid.clone());
        let active = d
            .places
            .values()
            .find(|p| p.attachment.attached_branch() == Some(&b.name));
        b.home = if let Some(p) = active {
            BranchHome::Active {
                place_id: p.id.clone(),
            }
        } else {
            match &b.home {
                BranchHome::Active { place_id } | BranchHome::Deferred { place_id }
                    if d.places.contains_key(place_id) =>
                {
                    BranchHome::Deferred {
                        place_id: place_id.clone(),
                    }
                }
                _ => BranchHome::Shelved,
            }
        };
        let tracking = selected.get(key).cloned();
        let remote_oid = tracking.as_ref().and_then(|r| remotes.get(r)).cloned();
        let prior = b.remote_cache.as_ref();
        let pr = prior.and_then(|r| r.pull_request.clone()).or_else(|| {
            tracking
                .as_ref()
                .and_then(|r| old.get(r))
                .and_then(|b| b.remote_cache.as_ref())
                .and_then(|r| r.pull_request.clone())
        });
        if tracking.is_some() || prior.is_some() {
            let observed_at_ms = prior
                .filter(|r| r.tracking_ref == tracking && r.remote_oid == remote_oid)
                .map_or_else(now_ms, |r| r.observed_at_ms);
            b.remote_cache = Some(RemoteObservation {
                tracking_ref: tracking,
                remote_oid,
                observed_at_ms,
                pull_request: pr,
            });
        }
    }
    let used: BTreeSet<_> = selected.values().cloned().collect();
    let mut wanted = BTreeSet::new();
    for (key, oid) in &remotes {
        let (_, name) = display_branch_name(key)
            .split_once('/')
            .ok_or_else(|| invalid("malformed remote ref"))?;
        if heads.contains_key(&local_branch_ref(name)) || used.contains(key) {
            continue;
        }
        wanted.insert(key.clone());
        let b = d.branches.entry(key.clone()).or_insert_with(|| {
            BranchRecord::observed(
                key.clone(),
                Some(oid.clone()),
                BranchHome::RemoteOnly {
                    remote_ref: key.clone(),
                },
                0,
            )
        });
        b.last_tip = Some(oid.clone());
        let prior = b.remote_cache.as_ref();
        b.remote_cache = Some(RemoteObservation {
            tracking_ref: Some(key.clone()),
            remote_oid: Some(oid.clone()),
            observed_at_ms: prior
                .filter(|r| {
                    r.tracking_ref.as_ref() == Some(key) && r.remote_oid.as_ref() == Some(oid)
                })
                .map_or_else(now_ms, |r| r.observed_at_ms),
            pull_request: prior.and_then(|r| r.pull_request.clone()),
        });
    }
    let obsolete: Vec<_> = d
        .branches
        .keys()
        .filter(|k| !heads.contains_key(*k) && !wanted.contains(*k))
        .cloned()
        .collect();
    for key in obsolete {
        if key.starts_with("refs/heads/") && d.branches[&key].shelf_id.is_some() {
            let b = d
                .branches
                .get_mut(&key)
                .ok_or_else(|| invalid("missing branch"))?;
            b.home = BranchHome::Shelved;
            b.last_tip = None;
            continue;
        }
        let removed = d
            .branches
            .remove(&key)
            .ok_or_else(|| invalid("missing branch"))?;
        let counterpart = key
            .strip_prefix("refs/remotes/")
            .and_then(|r| r.split_once('/'))
            .map(|(_, n)| local_branch_ref(n))
            .filter(|k| heads.contains_key(k));
        let parent = counterpart.as_deref().or(removed.logical_parent.as_deref());
        let target = counterpart
            .as_deref()
            .or(removed.merge_target.as_deref())
            .or(removed.logical_parent.as_deref());
        repair_incoming_branch_edges(&mut d.branches, &key, parent, target);
    }
    for (key, b) in &mut d.branches {
        if old.get(key) != Some(b) {
            b.updated_at_ms = now_ms();
        }
    }
    Ok(())
}
fn key(name: &str) -> String {
    if name.starts_with("refs/heads/") || name.starts_with("refs/remotes/") {
        name.into()
    } else {
        local_branch_ref(name)
    }
}
/// Bind a private shelf to a local branch without touching Git.
/// ```no_run
/// use vibe_wt::family::*;
/// let s = FamilyStore::new(std::path::Path::new("/repo/.git"));
/// set_branch_shelf_id(&s, "main", Some("s1".into()))?;
/// # Ok::<(), vibe_wt::WtError>(())
/// ```
pub fn set_branch_shelf_id(
    store: &FamilyStore,
    branch_ref_or_short: &str,
    shelf_id: Option<String>,
) -> WtResult<BranchRecord> {
    if shelf_id
        .as_deref()
        .is_some_and(|s| s.is_empty() || s.contains(['/', '\\', '\0', '\n', '\r']))
    {
        return Err(invalid("invalid shelf ID"));
    }
    let key = key(branch_ref_or_short);
    store
        .change(|doc| {
            let b = doc
                .branches
                .get_mut(&key)
                .ok_or_else(|| invalid(format!("unknown branch {key}")))?;
            if matches!(b.home, BranchHome::RemoteOnly { .. }) && shelf_id.is_some() {
                return Err(invalid("cannot attach shelf to remote-only branch"));
            }
            if b.shelf_id != shelf_id {
                b.shelf_id = shelf_id;
                b.updated_at_ms = now_ms();
            }
            Ok(b.clone())
        })
        .map(|(b, _)| b)
}
/// Store explicitly supplied PR evidence without any network operation.
/// ```no_run
/// use vibe_wt::family::*;
/// fn observe(s: &FamilyStore, p: PullRequestObservation) -> vibe_wt::WtResult<BranchRecord> { record_cached_pr_observation(s, "main", p) }
/// ```
pub fn record_cached_pr_observation(
    store: &FamilyStore,
    branch_ref_or_short: &str,
    pr: PullRequestObservation,
) -> WtResult<BranchRecord> {
    if pr.state.trim().is_empty()
        || pr.base_ref.trim().is_empty()
        || !is_valid_hex_oid(&pr.head_oid)
    {
        return Err(invalid("invalid PR observation"));
    }
    let key = key(branch_ref_or_short);
    store
        .change(|doc| {
            let b = doc
                .branches
                .get_mut(&key)
                .ok_or_else(|| invalid(format!("unknown branch {key}")))?;
            let prior = b.remote_cache.clone();
            let cache = b.remote_cache.get_or_insert(RemoteObservation {
                tracking_ref: None,
                remote_oid: None,
                observed_at_ms: 0,
                pull_request: None,
            });
            cache.pull_request = Some(pr);
            if b.remote_cache != prior {
                b.updated_at_ms = now_ms();
            }
            Ok(b.clone())
        })
        .map(|(b, _)| b)
}
