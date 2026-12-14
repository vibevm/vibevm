//! Read-only Wave 1A foundation checks over refs, physical places and allocated slots.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::*;
use crate::WtResult;
use std::collections::{BTreeMap, BTreeSet};
/// Counts from a successful complete foundation check.
/// ```
/// use vibe_wt::family::InvariantReport;
/// let r = InvariantReport { checked_commits: 0, places: 0, branches: 0, slots: 0 };
/// assert_eq!(r.checked_commits, 0);
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InvariantReport {
    pub checked_commits: usize,
    pub places: usize,
    pub branches: usize,
    pub slots: usize,
}
fn reachable(common: &std::path::Path, oid: &str, prefixes: &[&str]) -> WtResult<()> {
    if !is_valid_hex_oid(oid) {
        return Err(invalid("invalid required commit OID"));
    }
    let commit = format!("{oid}^{{commit}}");
    reconcile_branches::git(
        common,
        &[
            "--git-dir=.",
            "rev-parse",
            "--verify",
            "--end-of-options",
            &commit,
        ],
        false,
    )?;
    let contains = format!("--contains={oid}");
    let mut args = vec![
        "--git-dir=.",
        "for-each-ref",
        "--format=%(refname)",
        &contains,
    ];
    args.extend_from_slice(prefixes);
    if reconcile_branches::git(common, &args, false)?
        .trim()
        .is_empty()
    {
        return Err(invalid(format!("unreachable required commit {oid}")));
    }
    Ok(())
}
/// Verify commit protection, graph/inventory agreement, slot uniqueness and Git integrity.
/// ```no_run
/// let repo = vibe_wt::RepoContext::discover(std::path::Path::new("/repo"))?;
/// let report = vibe_wt::family::verify_family_invariants(&repo, &[])?;
/// # Ok::<(), vibe_wt::WtError>(())
/// ```
pub fn verify_family_invariants(
    repo: &crate::RepoContext,
    must_reach_oids: &[String],
) -> WtResult<InvariantReport> {
    let common = &repo.git_common_dir;
    for oid in must_reach_oids {
        reachable(
            common,
            oid,
            &["refs/heads/", "refs/vwt/backup/", "refs/vwt/shelf/"],
        )?;
    }
    let doc = FamilyStore::new(common).read()?;
    if doc.schema != FAMILY_SCHEMA_VERSION {
        return Err(invalid("family schema is not v2"));
    }
    doc.validate()?;
    for b in doc.branches.values() {
        for oid in &b.fork_frontier {
            reachable(
                common,
                oid,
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
    let inv = inventory::read_readonly(common)?;
    let live: BTreeMap<_, _> = inv
        .iter()
        .filter(|(_, w)| !w.prunable && (w.locked || std::path::Path::new(&w.path).exists()))
        .map(|(id, w)| (id.as_str(), (w.path.as_str(), inventory::observed(w).0)))
        .collect();
    let places: BTreeMap<_, _> = doc
        .places
        .values()
        .filter(|p| !matches!(p.attachment, PlaceAttachment::Missing))
        .map(|p| (p.git_id.as_str(), (p.path.as_str(), p.attachment.clone())))
        .collect();
    if live != places {
        return Err(invalid("places differ from live Git inventory"));
    }
    let slots = crate::SlotAllocator::new(common, &repo.repo_name, crate::DEFAULT_PORT_STRIDE)
        .list_unlocked()?;
    let mut assigned = BTreeMap::new();
    for s in &slots {
        if s.slot != 0
            && assigned
                .insert(s.slot, &s.path)
                .is_some_and(|p| p != &s.path)
        {
            return Err(invalid("duplicate non-zero slot"));
        }
    }
    reconcile_branches::git(
        common,
        &["--git-dir=.", "fsck", "--no-progress", "--no-dangling"],
        false,
    )?;
    let checked: BTreeSet<_> = must_reach_oids.iter().collect();
    Ok(InvariantReport {
        checked_commits: checked.len(),
        places: doc.places.len(),
        branches: doc.branches.len(),
        slots: slots.len(),
    })
}
