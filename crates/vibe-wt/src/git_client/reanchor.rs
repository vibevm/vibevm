#![deny(unsafe_code)]
//! Rebuild ownership from the actual HEAD, index and worktree, never hunk ordinals.
use super::{
    hunk_key::{Base, HunkKey},
    *,
};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct ReanchorReport {
    pub place: PlaceChangelists,
    pub frozen: bool,
    pub notices: Vec<String>,
}

pub(crate) fn refresh_checkout(root: &Path) -> WtResult<()> {
    let repo = RepoContext::discover(root)?;
    let family = crate::family::FamilyStore::new(&repo.git_common_dir).read()?;
    let id = place_id::resolve_place_id(
        root,
        &repo.git_common_dir,
        family
            .places
            .values()
            .find(|p| Path::new(&p.path) == root)
            .map(|p| p.id.as_str()),
    );
    reanchor_place(root, &ChangelistStore::new(&repo.git_common_dir), &id)?;
    Ok(())
}

/// Freeze ownership throughout conflict resolution. Publish only the final projection.
pub fn reanchor_place(
    repo_root: &Path,
    store: &ChangelistStore,
    place_id: &str,
) -> WtResult<ReanchorReport> {
    let repo = RepoContext::discover(repo_root)?;
    let before = store.checkout_place(place_id, repo_root, false)?;
    let conflicts = ConflictSet::inspect(&repo, repo_root)?;
    if conflicts.in_progress.is_some()
        || conflicts.other_in_progress_op.is_some()
        || !conflicts.entries.is_empty()
    {
        return Ok(ReanchorReport {
            place: before,
            frozen: true,
            notices: vec![],
        });
    }
    let tip = head(&repo, repo_root)?;
    let tree = ChangeTree::inspect(&repo, repo_root)?;
    let live = live::Live::inspect(&repo, repo_root, &tree)?;
    let place = project(&repo, repo_root, before.clone(), &live, tip.clone())?;
    if tip != head(&repo, repo_root)? {
        return Err(invalid("HEAD moved during changelist refresh"));
    }
    let notices = place.notices[before.notices.len()..].to_vec();
    let place = store.publish_projection(place_id, repo_root, &before, place)?;
    Ok(ReanchorReport {
        place,
        notices,
        frozen: false,
    })
}

pub(super) fn head(repo: &RepoContext, root: &Path) -> WtResult<Option<String>> {
    optional_git(repo, root, &["rev-parse", "--verify", "HEAD^{commit}"])
}

pub(super) fn project(
    repo: &RepoContext,
    root: &Path,
    mut place: PlaceChangelists,
    live: &live::Live,
    tip: Option<String>,
) -> WtResult<PlaceChangelists> {
    if place.base_head != tip || place.base_head.is_none() {
        migrate(repo, root, &mut place, &live.keys, tip.as_deref())?;
    }
    place.reconcile(&live.paths, &live.keys)?;
    place.base_head = tip;
    Ok(place)
}

// A rename must have a single destination, not a copy competing with an R record.
fn renames(
    repo: &RepoContext,
    root: &Path,
    old: &str,
    new: &str,
) -> WtResult<HashMap<Vec<u8>, (Vec<u8>, bool)>> {
    if !matches!(old.len(), 40 | 64) || !old.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Ok(HashMap::new());
    }
    let out = repo.git(
        root,
        &[
            "diff",
            "--name-status",
            "-z",
            "--no-ext-diff",
            "-M",
            "-C",
            "--find-copies-harder",
            old,
            new,
            "--",
        ],
    )?;
    if !out.success {
        return Ok(HashMap::new());
    }
    let mut fields = out.stdout.split(|b| *b == 0);
    let mut dests = HashMap::new();
    let mut copies = HashSet::new();
    while let Some(status) = fields.next().filter(|s| !s.is_empty()) {
        let src = fields.next().ok_or_else(|| invalid("missing diff path"))?;
        if matches!(status[0], b'R' | b'C') {
            let dest = fields
                .next()
                .ok_or_else(|| invalid("missing rename destination"))?;
            if status[0] == b'C' {
                copies.insert(src);
            }
            dests.insert(dest.to_vec(), (src.to_vec(), status[0] == b'R'));
        }
    }
    for (src, unique) in dests.values_mut() {
        *unique &= !copies.contains(src.as_slice());
    }
    Ok(dests)
}

fn blob(repo: &RepoContext, root: &Path, base: &Base) -> WtResult<Vec<u8>> {
    let Base::Blob { oid, .. } = base else {
        return Err(invalid("missing base blob"));
    };
    let id = oid.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let size = git(repo, root, &["cat-file", "-s", &id])?;
    if std::str::from_utf8(&size)
        .map_err(invalid)?
        .trim()
        .parse::<usize>()
        .map_err(invalid)?
        > RAW_HUNK_HARD_BYTES
    {
        return Err(invalid("base too large"));
    }
    git(repo, root, &["cat-file", "blob", &id])
}

struct Shift {
    start: u64,
    end: u64,
    delta: i64,
}
fn shifts(repo: &RepoContext, root: &Path, a: &Base, b: &Base) -> WtResult<Vec<Shift>> {
    if a == b {
        return Ok(vec![]);
    }
    let mut delta = 0;
    Ok(
        canonical_hunks(repo, root, &blob(repo, root, a)?, &blob(repo, root, b)?)?
            .into_iter()
            .map(|h| {
                let start = (h.old_start - usize::from(h.old_count != 0)) as u64;
                delta += h.new_count as i64 - h.old_count as i64;
                Shift {
                    start,
                    end: start + h.old_count as u64,
                    delta,
                }
            })
            .collect(),
    )
}
fn mapped(key: &HunkKey, changes: &[Shift]) -> Option<u64> {
    let start = key.old_start0;
    let i = changes.partition_point(|s| {
        s.end < start || (s.end == start && (key.old_len != 0 || s.start != start))
    });
    if changes.get(i).is_some_and(|s| {
        s.start < start + key.old_len || (s.start == start && key.old_len == 0 && s.end == start)
    }) {
        return None;
    }
    start.checked_add_signed(if i == 0 { 0 } else { changes[i - 1].delta })
}

fn migrate(
    repo: &RepoContext,
    root: &Path,
    p: &mut PlaceChangelists,
    keys: &[HunkKey],
    tip: Option<&str>,
) -> WtResult<()> {
    let mut old: HashMap<&[u8], Vec<_>> = HashMap::new();
    for (i, l) in p.lists.iter().enumerate() {
        for k in &l.hunks {
            old.entry(&k.path).or_default().push((k, i));
        }
        for path in &l.paths {
            for a in p.anchors.iter().filter(|a| a.key.path == path.as_bytes()) {
                old.entry(&a.key.path).or_default().push((&a.key, i));
            }
        }
    }
    if old.is_empty() || keys.is_empty() {
        return Ok(());
    }
    let names = match (p.base_head.as_deref(), tip) {
        (Some(a), Some(b)) if keys.iter().any(|k| !old.contains_key(k.path.as_slice())) => {
            renames(repo, root, a, b)?
        }
        _ => HashMap::new(),
    };
    let mut groups: HashMap<&[u8], Vec<_>> = HashMap::new();
    for key in keys {
        groups.entry(&key.path).or_default().push(key);
    }
    let mut assigned = Vec::new();
    let mut replaced = HashSet::new();
    let active = p
        .lists
        .iter()
        .position(|l| l.id == p.active_id)
        .ok_or_else(|| invalid("missing active list"))?;
    for (path, current) in groups {
        let (src, unique) = names
            .get(path)
            .map_or((path, true), |(s, u)| (s.as_slice(), *u));
        let Some(prior) = old.get(src) else { continue };
        let base = &current[0].base;
        if src == path && prior.iter().all(|(k, _)| &k.base == base) {
            continue;
        }
        replaced.insert(path);
        let changes = shifts(repo, root, &prior[0].0.base, base).ok();
        let mut projected = HashMap::new();
        for (k, i) in prior {
            if let Some(pos) = changes.as_deref().and_then(|s| mapped(k, s)) {
                let mut next = (*k).clone();
                next.old_start0 = pos;
                next.path = path.to_vec();
                next.base = base.clone();
                projected.entry(next).or_insert_with(Vec::new).push(*i);
            }
        }
        for key in current {
            // Equality checks mapped bounds, both payload hashes and both three-line contexts.
            let owner = match projected.get(key).map(Vec::as_slice) {
                Some([i]) if unique => *i,
                _ => {
                    let owners = prior
                        .iter()
                        .map(|(_, i)| p.lists[*i].display_name(false))
                        .collect::<std::collections::BTreeSet<_>>()
                        .into_iter()
                        .collect::<Vec<_>>()
                        .join(", ");
                    p.notices.push(format!(
                        "{} @{} -{}: {} → {} (base changed)",
                        String::from_utf8_lossy(path),
                        key.old_start0 + 1,
                        key.old_len,
                        owners,
                        p.lists[active].display_name(false)
                    ));
                    active
                }
            };
            assigned.push((owner, key));
        }
    }
    for l in &mut p.lists {
        l.paths.retain(|s| !replaced.contains(s.as_bytes()));
        l.hunks.retain(|k| !replaced.contains(k.path.as_slice()));
    }
    for (i, k) in assigned {
        p.lists[i].hunks.push(k.clone());
    }
    Ok(())
}
