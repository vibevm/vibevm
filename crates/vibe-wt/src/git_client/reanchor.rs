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
    refresh(root, &ChangelistStore::new(&repo.git_common_dir), &id, true)?;
    Ok(())
}

/// Freeze ownership throughout conflict resolution. Publish only the final projection.
pub fn reanchor_place(
    repo_root: &Path,
    store: &ChangelistStore,
    place_id: &str,
) -> WtResult<ReanchorReport> {
    refresh(repo_root, store, place_id, false)
}
fn refresh(
    repo_root: &Path,
    store: &ChangelistStore,
    place_id: &str,
    preserve_snapshot: bool,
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
    let mut live = live::Live::inspect(&repo, repo_root, &tree)?;
    live.paths.extend(
        tree.entries
            .iter()
            .filter(|e| {
                e.kind == ChangeKind::Untracked
                    && before.lists.iter().any(|l| l.paths.contains(&e.rel_path))
            })
            .map(|e| e.rel_path.clone()),
    );
    let mut place = project(&repo, repo_root, before.clone(), &live, tip.clone())?;
    verify_marks(&repo, repo_root, &tree, &live, &before, &mut place);
    // Exact shelf and undo snapshots may predate base_head. A matching
    // projection is a verification, not a new generation of the layout.
    if preserve_snapshot && before.base_head.is_none() {
        place.base_head = None;
        if place != before {
            place.base_head = tip.clone();
        }
    }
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

// A normalized key can still exist in the other layer (or after a CRLF change).
fn verify_marks(
    repo: &RepoContext,
    root: &Path,
    tree: &ChangeTree,
    live: &live::Live,
    before: &PlaceChangelists,
    place: &mut PlaceChangelists,
) {
    use hunk_key::{Fingerprint, Layer, SelectionKey};
    let previous: HashSet<_> = before.anchors.iter().map(|a| &a.key).collect();
    let changed: HashSet<_> = live
        .work
        .values()
        .filter(|keys| keys.iter().any(|key| !previous.contains(key)))
        .flatten()
        .collect();
    let mut fingerprints = HashMap::new();
    let mut keep = |m: &mut SelectionKey| {
        let Ok(path) = std::str::from_utf8(&m.anchor.path) else {
            return false;
        };
        let staged = m.layer == Layer::HeadIndex;
        let source = fingerprints
            .entry((path.to_owned(), staged))
            .or_insert_with(|| {
                let entry = tree.entries.iter().find(|e| e.rel_path == path)?;
                if staged {
                    let raw = git(repo, root, &["ls-files", "-s", "-z", "--", path]).ok()?;
                    let mut fields = std::str::from_utf8(&raw).ok()?.split_whitespace();
                    let mode = u32::from_str_radix(fields.next()?, 8).ok()?;
                    let oid = fields.next()?;
                    let size = git(repo, root, &["cat-file", "-s", oid]).ok()?;
                    if std::str::from_utf8(&size)
                        .ok()?
                        .trim()
                        .parse::<usize>()
                        .ok()?
                        > RAW_HUNK_HARD_BYTES
                    {
                        return None;
                    }
                    Some(Fingerprint::source(
                        mode,
                        &git(repo, root, &["cat-file", "blob", oid]).ok()?,
                    ))
                } else {
                    if entry.is_symlink
                        || entry.is_dir
                        || entry.size_bytes? > RAW_HUNK_HARD_BYTES as u64
                    {
                        return None;
                    }
                    let bytes = std::fs::read(safe_path(root, path).ok()?).ok()?;
                    Some(Fingerprint::source(entry.new_mode?, &bytes))
                }
            });
        // An unrelated new hunk changes the file digest, not a whole-hunk
        // choice. Never transfer line marks or match across index layers.
        if m.layer == Layer::HeadWork
            && m.lines.is_empty()
            && let Some(digest) = *source
            && changed.contains(&m.anchor)
        {
            m.source_digest = digest;
        }
        source.as_ref() == Some(&m.source_digest)
    };
    place.selection.included.retain_mut(&mut keep);
    place.selection.excluded.retain_mut(keep);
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

pub(super) struct CommitLayout {
    before: PlaceChangelists,
    id: String,
}
impl CommitLayout {
    pub(super) fn capture(repo: &RepoContext, root: &Path, tip: Option<String>) -> WtResult<Self> {
        let live = live::Live::inspect(repo, root, &ChangeTree::inspect(repo, root)?)?;
        let stored = live.store.checkout_place(&live.id, root, false)?;
        let before = project(repo, root, stored, &live, tip)?;
        Ok(Self {
            before,
            id: live.id,
        })
    }
    pub(super) fn finish(&self, root: &Path, live: &live::Live) -> WtResult<PlaceChangelists> {
        let repo = RepoContext::discover(root)?;
        if self.id != live.id {
            return Err(invalid("checkout identity changed during commit"));
        }
        let mut after = project(&repo, root, self.before.clone(), live, head(&repo, root)?)?;
        let candidates = self
            .before
            .lists
            .iter()
            .filter(|l| {
                l.id != DEFAULT_CHANGELIST_ID
                    && l.id != after.active_id
                    && l.comment.is_empty()
                    && (!l.paths.is_empty() || !l.hunks.is_empty())
            })
            .map(|l| l.id.as_str())
            .collect::<HashSet<_>>();
        if candidates.is_empty() || after.notices.len() != self.before.notices.len() {
            return Ok(after);
        }
        let env = crate::WtEnv::from_process();
        let settings = env
            .vibe_settings
            .or_else(|| env.home.map(|p| p.join(".vibe")))
            .map(|p| p.join("settings.toml"))
            .unwrap_or_default();
        let common = &repo.git_common_dir;
        if crate::config::resolve_git_settings(common, &settings)
            .is_ok_and(|s| s.delete_empty_inactive_on_commit)
            && let Ok((_guard, protected)) = shelf_references(common)
        {
            after.lists.retain(|l| {
                !candidates.contains(l.id.as_str())
                    || !l.paths.is_empty()
                    || !l.hunks.is_empty()
                    || protected.contains(&l.id)
            });
        }
        Ok(after)
    }
}
// Already holding the list lock: never wait for the shelf lock in reverse order.
// A busy, corrupt or inaccessible shelf store protects all lists.
fn shelf_references(common: &Path) -> WtResult<(std::fs::File, HashSet<String>)> {
    let path = common.join("vwt/shelves.lock");
    changelist_io::check(&path, false)?;
    let file = changelist_io::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(invalid)?;
    file.try_lock().map_err(invalid)?;
    let store = crate::shelf::ShelfStore::new(common);
    let mut ids = HashSet::new();
    if changelist_io::check(&store.shelves_dir(), true)? {
        for entry in std::fs::read_dir(store.shelves_dir()).map_err(invalid)? {
            let name = entry
                .map_err(invalid)?
                .file_name()
                .into_string()
                .map_err(|_| invalid("invalid shelf name"))?;
            if let Some(snapshot) = store.read_manifest(&name)?.changelists {
                ids.extend(snapshot.place.lists.into_iter().map(|l| l.id));
            }
        }
    }
    Ok((file, ids))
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
