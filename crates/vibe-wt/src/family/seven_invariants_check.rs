//! Seven release invariants, evaluated without publishing repository state.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{
    seven_invariants::{dangling, git_bytes, resources},
    *,
};
use crate::{WtError, WtResult, canonicalize_with_parents as canon};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
pub(super) fn tag(k: u8, error: impl std::fmt::Display) -> WtError {
    invalid(format!("invariant-{k}: {error}"))
}
fn git(common: &Path, args: &[&str], k: u8) -> WtResult<Vec<u8>> {
    let mut argv = vec!["--no-optional-locks", "--git-dir=."];
    argv.extend_from_slice(args);
    git_bytes(common, &argv).map_err(|e| tag(k, e))
}
fn reachable(common: &Path, oid: &str, k: u8, refs: &[&str]) -> WtResult<()> {
    let failure = || {
        tag(
            k,
            if k == 1 {
                format!("unreachable required commit {oid}")
            } else {
                format!("unreachable fork frontier {oid}")
            },
        )
    };
    if !is_valid_hex_oid(oid) {
        return Err(failure());
    }
    git(
        common,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{oid}^{{commit}}"),
        ],
        k,
    )
    .map_err(|_| failure())?;
    let contains = format!("--contains={oid}");
    let mut args = vec!["for-each-ref", "--format=%(refname)", &contains];
    args.extend_from_slice(refs);
    if git(common, &args, k)?.iter().all(u8::is_ascii_whitespace) {
        return Err(failure());
    }
    Ok(())
}
fn place<'a>(doc: &'a FamilyDocument, ep: &ExpectedPlaceState, k: u8) -> WtResult<&'a PlaceRecord> {
    doc.places
        .get(&ep.place_id)
        .ok_or_else(|| tag(k, format!("missing place {}", ep.place_id)))
}
fn shelves(
    repo: &crate::RepoContext,
    doc: &FamilyDocument,
    ex: &SevenInvariantExpectations,
) -> WtResult<usize> {
    let store = crate::ShelfStore::new(&repo.git_common_dir);
    let dir = store.shelves_dir();
    let mut published = BTreeMap::new();
    match fs::symlink_metadata(&dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(tag(2, e)),
        Ok(m) => {
            if !m.is_dir() || vibe_reflink::is_symlink_or_junction(&m) {
                return Err(tag(2, "unsafe shelves directory"));
            }
            let mut names = fs::read_dir(&dir)
                .map_err(|e| tag(2, e))?
                .map(|e| e.map(|e| e.file_name()))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| tag(2, e))?;
            names.sort();
            for name in names {
                let name = name
                    .into_string()
                    .map_err(|_| tag(2, "non-UTF8 shelf ID"))?;
                if name.starts_with(".staging-") {
                    return Err(tag(2, "leftover shelf staging directory"));
                }
                let manifest = store.read_manifest(&name).map_err(|e| tag(2, e))?;
                if crate::ops_merge::resolve_ref_commit(repo, &format!("refs/vwt/shelf/{name}"))
                    .map_err(|e| tag(2, e))?
                    != Some(manifest.base_oid.clone())
                {
                    return Err(tag(2, format!("shelf pin mismatch {name}")));
                }
                published.insert(name, manifest);
            }
        }
    }
    let refs = git(
        &repo.git_common_dir,
        &["for-each-ref", "--format=%(refname)", "refs/vwt/shelf/"],
        2,
    )?;
    for r in String::from_utf8_lossy(&refs).lines() {
        if !r
            .strip_prefix("refs/vwt/shelf/")
            .is_some_and(|id| published.contains_key(id))
        {
            return Err(tag(2, format!("shelf pin lacks payload {r}")));
        }
    }
    for b in doc.branches.values() {
        if let Some(sid) = &b.shelf_id
            && !published.contains_key(sid)
        {
            return Err(tag(2, format!("branch shelf missing {sid}")));
        }
    }
    for exp in &ex.expected_shelves {
        if doc
            .branches
            .get(&exp.branch_full_ref)
            .and_then(|b| b.shelf_id.as_deref())
            != Some(exp.shelf_id.as_str())
        {
            return Err(tag(2, "expected branch shelf differs"));
        }
        let m = published
            .get(&exp.shelf_id)
            .ok_or_else(|| tag(2, "expected shelf absent"))?;
        for (actual, expected) in [
            (&m.staged_entries, &exp.expected_staged),
            (&m.working_entries, &exp.expected_working),
            (&m.untracked_entries, &exp.expected_untracked),
        ] {
            let actual: BTreeMap<_, _> =
                actual.iter().map(|e| (e.path.as_str(), &e.entry)).collect();
            let expected: BTreeMap<_, _> = expected.iter().map(|(p, e)| (p.as_str(), e)).collect();
            for path in actual
                .keys()
                .chain(expected.keys())
                .copied()
                .collect::<BTreeSet<_>>()
            {
                use crate::shelf::ShelfEntryKind as A;
                use ExpectedShelfEntry as E;
                let matches = match (actual.get(path), expected.get(path)) {
                    (Some(A::Deleted), Some(E::Deleted)) => true,
                    (Some(A::Symlink { target, .. }), Some(E::Symlink { target: wanted })) => {
                        target == wanted
                    }
                    (
                        Some(A::RegularFile {
                            executable, sha256, ..
                        }),
                        Some(E::RegularFile {
                            executable: wanted,
                            bytes,
                        }),
                    ) => {
                        executable == wanted
                            && fs::read(dir.join(&exp.shelf_id).join("blobs").join(sha256))
                                .map_err(|e| tag(2, e))?
                                == *bytes
                    }
                    _ => false,
                };
                if !matches {
                    return Err(tag(
                        2,
                        format!("shelf entry mismatch in `{}` at `{path}`", exp.shelf_id),
                    ));
                }
            }
        }
    }
    Ok(published.len())
}
fn preservation(
    repo: &crate::RepoContext,
    env: &crate::WtEnv,
    doc: &FamilyDocument,
    ex: &SevenInvariantExpectations,
) -> WtResult<usize> {
    let common = &repo.git_common_dir;
    let slots = crate::SlotAllocator::new(common, &repo.repo_name, crate::DEFAULT_PORT_STRIDE)
        .list_unlocked()
        .map_err(|e| tag(5, e))?;
    let mut assigned = BTreeMap::new();
    for s in &slots {
        if s.slot != 0
            && assigned
                .insert(s.slot, canon(&s.path))
                .is_some_and(|p| p != canon(&s.path))
        {
            return Err(tag(5, "duplicate non-zero slot"));
        }
    }
    let sleeping = crate::ops_sleep::read_sleep_records_readonly(common).map_err(|e| tag(5, e))?;
    let lifetimes = crate::lifetime::read_lifetimes_readonly(common).map_err(|e| tag(5, e))?;
    for paths in [
        sleeping
            .iter()
            .map(|r| canon(&r.worktree_path))
            .collect::<Vec<_>>(),
        lifetimes.iter().map(|r| canon(&r.worktree_path)).collect(),
    ] {
        if paths.iter().collect::<BTreeSet<_>>().len() != paths.len() {
            return Err(tag(5, "duplicate lifecycle path"));
        }
    }
    let slot_map: BTreeMap<PathBuf, u32> = slots.iter().map(|s| (canon(&s.path), s.slot)).collect();
    for ep in &ex.expected_places {
        let p = place(doc, ep, 5)?;
        let path = canon(Path::new(&p.path));
        if let Some(slot) = ep.expected_slot
            && crate::resolve_effective_port_slot(repo, &slot_map, &path) != Some(slot)
        {
            return Err(tag(5, format!("slot mismatch in place {}", p.id)));
        }
        if let Some(wanted) = &ep.expected_lease {
            let actual = crate::lease::inspect_worktree_lease_readonly(common, &path)
                .map_err(|e| tag(5, e))?;
            let matches = match wanted {
                None => actual.is_none(),
                Some(r) => matches!(actual, Some((ref a, true)) if a == r),
            };
            if !matches {
                return Err(tag(5, format!("lease record mismatch in place {}", p.id)));
            }
        }
        if let Some(wanted) = ep.require_sleeping
            && sleeping.iter().any(|r| canon(&r.worktree_path) == path) != wanted
        {
            return Err(tag(5, format!("sleep state mismatch in place {}", p.id)));
        }
        if let Some(wanted) = &ep.expected_lifetime {
            let actual = lifetimes.iter().find(|r| canon(&r.worktree_path) == path);
            let matches = match wanted {
                None => actual.is_none(),
                Some(r) => actual.is_some_and(|a| {
                    canon(&a.worktree_path) == canon(&r.worktree_path)
                        && a.policy == r.policy
                        && a.created_at_epoch_secs == r.created_at_epoch_secs
                        && a.updated_at_epoch_secs == r.updated_at_epoch_secs
                        && a.agent_choice_recorded == r.agent_choice_recorded
                }),
            };
            if !matches {
                return Err(tag(
                    5,
                    format!("lifetime record mismatch in place {}", p.id),
                ));
            }
        }
        resources(repo, env, p, ep)?;
    }
    Ok(slots.len())
}
/// Verify all seven invariants without changing repository, worktree or user files.
/// ```no_run
/// let r = vibe_wt::RepoContext::discover(std::path::Path::new("/repo"))?;
/// vibe_wt::family::verify_seven_invariants(&r, &vibe_wt::WtEnv::empty(), &Default::default())?;
/// # Ok::<(), vibe_wt::WtError>(())
/// ```
pub fn verify_seven_invariants(
    repo: &crate::RepoContext,
    env: &crate::WtEnv,
    expectations: &SevenInvariantExpectations,
) -> WtResult<SevenInvariantReport> {
    crate::git::audit::without_preview_writes(|| verify(repo, env, expectations))
}
fn verify(
    repo: &crate::RepoContext,
    env: &crate::WtEnv,
    ex: &SevenInvariantExpectations,
) -> WtResult<SevenInvariantReport> {
    let common = &repo.git_common_dir;
    let doc = FamilyStore::new(common).read().map_err(|e| tag(4, e))?;
    let mut required: BTreeSet<String> = ex.must_reach_oids.iter().cloned().collect();
    for p in doc
        .places
        .values()
        .filter(|p| !matches!(p.attachment, PlaceAttachment::Missing))
    {
        required.extend(p.head_cursor.as_ref().and_then(|c| c.head_oid.clone()));
        if let PlaceAttachment::Detached { oid: Some(oid) } = &p.attachment {
            required.insert(oid.clone());
        }
    }
    for b in doc.branches.values() {
        if b.full_ref.starts_with("refs/heads/")
            && crate::ops_merge::resolve_ref_commit(repo, &b.full_ref)
                .map_err(|e| tag(1, e))?
                .is_some()
        {
            required.extend(b.last_tip.clone());
        }
    }
    for oid in &required {
        reachable(
            common,
            oid,
            1,
            &["refs/heads/", "refs/vwt/backup/", "refs/vwt/shelf/"],
        )?;
    }
    let verified_shelves = shelves(repo, &doc, ex)?;
    let mut verified_indexes = 0;
    for ep in &ex.expected_places {
        if let Some(expected) = &ep.expected_index {
            let p = place(&doc, ep, 2)?;
            let actual = capture_index_oracle(repo, Path::new(&p.path)).map_err(|e| tag(2, e))?;
            if actual != *expected {
                let key = actual
                    .entries
                    .keys()
                    .chain(expected.entries.keys())
                    .filter(|k| actual.entries.get(*k) != expected.entries.get(*k))
                    .min();
                if let Some((path, stage)) = key {
                    return Err(tag(
                        2,
                        format!(
                            "index oracle mismatch in place {} at `{path}` (stage {stage})",
                            p.id
                        ),
                    ));
                }
            }
            verified_indexes += 1;
        }
    }
    let objects = git(
        common,
        &["cat-file", "--batch-all-objects", "--batch-check"],
        2,
    )?;
    let scanned_git_objects = objects
        .split(|b| *b == b'\n')
        .filter(|l| !l.is_empty())
        .count();
    if !ex.forbidden_git_object_substrings.is_empty() {
        let raw = git(common, &["cat-file", "--batch-all-objects", "--batch"], 2)?;
        if ex
            .forbidden_git_object_substrings
            .iter()
            .any(|n| !n.is_empty() && raw.windows(n.len()).any(|w| w == n))
        {
            return Err(tag(
                2,
                "forbidden secret bytes found in Git object database",
            ));
        }
    }
    for p in doc.places.values() {
        if !matches!(p.attachment, PlaceAttachment::Missing) && Path::new(&p.path).is_dir() {
            dangling(Path::new(&p.path), true, &p.id)?;
        }
    }
    for ep in &ex.expected_places {
        let p = place(&doc, ep, 3)?;
        for rel in &ep.must_exist_ignored_paths {
            let path = Path::new(&p.path).join(rel);
            let exists = fs::symlink_metadata(&path).is_ok_and(|m| {
                !vibe_reflink::is_symlink_or_junction(&m) || fs::metadata(&path).is_ok()
            });
            if !exists {
                return Err(tag(
                    3,
                    format!("missing required ignored path `{rel}` in place {}", p.id),
                ));
            }
            let out = crate::git::run_git(
                Path::new(&p.path),
                &["--no-optional-locks", "check-ignore", "-q", "--", rel],
                &[],
                None,
            )
            .map_err(|e| tag(3, e))?;
            if out.status_code != Some(0) {
                return Err(tag(
                    3,
                    format!("path is not git-ignored `{rel}` in place {}", p.id),
                ));
            }
        }
    }
    if doc.schema != FAMILY_SCHEMA_VERSION {
        return Err(tag(4, "family schema is not v2"));
    }
    doc.validate().map_err(|e| tag(4, e))?;
    if !ex.allow_pending_family_ops && !doc.pending.is_empty() {
        return Err(tag(4, "unexpected pending family operations"));
    }
    for b in doc.branches.values() {
        for oid in &b.fork_frontier {
            reachable(
                common,
                oid,
                4,
                &[
                    "refs/heads/",
                    "refs/remotes/",
                    "refs/tags/",
                    "refs/vwt/backup/",
                    "refs/vwt/shelf/",
                ],
            )?;
        }
    }
    let inv = inventory::read_readonly(common).map_err(|e| tag(4, e))?;
    let live: BTreeMap<_, _> = inv
        .iter()
        .filter(|(_, w)| !w.prunable && (w.locked || Path::new(&w.path).exists()))
        .map(|(id, w)| (id.as_str(), (w.path.as_str(), inventory::observed(w).0)))
        .collect();
    let places: BTreeMap<_, _> = doc
        .places
        .values()
        .filter(|p| !matches!(p.attachment, PlaceAttachment::Missing))
        .map(|p| (p.git_id.as_str(), (p.path.as_str(), p.attachment.clone())))
        .collect();
    if live != places {
        return Err(tag(4, "places differ from live Git inventory"));
    }
    let verified_slots = preservation(repo, env, &doc, ex)?;
    git(
        common,
        &["fsck", "--full", "--no-progress", "--no-dangling"],
        6,
    )?;
    let cfg = crate::ResolvedConfig::load(
        repo,
        repo.worktree_root.as_deref(),
        env,
        &Default::default(),
    )
    .map_err(|e| tag(6, e))?;
    let prefs = crate::config::load_user_prefs(env).map_err(|e| tag(6, e))?;
    let leaks = crate::ops_inspect::detect_leaks_readonly(repo, env, &cfg, prefs.undo_history_secs)
        .map_err(|e| tag(6, e))?;
    if let Some(f) = leaks
        .iter()
        .find(|f| !ex.allowed_leak_classes.contains(&f.class))
    {
        return Err(tag(
            6,
            format!(
                "unexpected leak {:?} on `{}`: {}",
                f.class, f.subject, f.detail
            ),
        ));
    }
    let mut verified_oracles = 0;
    for ep in &ex.expected_places {
        if let Some(expected) = &ep.expected_oracle {
            let p = place(&doc, ep, 7)?;
            let actual = capture_worktree_oracle(Path::new(&p.path)).map_err(|e| tag(7, e))?;
            if actual != *expected {
                let key = actual
                    .entries
                    .keys()
                    .chain(expected.entries.keys())
                    .filter(|k| actual.entries.get(*k) != expected.entries.get(*k))
                    .min();
                if let Some(path) = key {
                    return Err(tag(
                        7,
                        format!("oracle mismatch in place {} at `{path}`", p.id),
                    ));
                }
            }
            verified_oracles += 1;
        }
    }
    Ok(SevenInvariantReport {
        checked_commits: required.len(),
        scanned_git_objects,
        verified_shelves,
        verified_places: doc.places.len(),
        verified_branches: doc.branches.len(),
        verified_slots,
        verified_indexes,
        verified_oracles,
    })
}
