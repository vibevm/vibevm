//! Stable traversal, selection, and wire formats for family queries.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::*;
use crate::{RepoContext, WtResult, lock_guard};
use serde::Serialize;
use std::{path::Path, time::Duration};

pub(crate) fn select<'a>(
    doc: &'a FamilyDocument,
    repo: &RepoContext,
    cwd: &Path,
    text: &str,
) -> WtResult<&'a FamilyNode> {
    let selector = FamilySelector::from(text);
    let path_match = |value: &str, n: &FamilyNode| {
        crate::canonicalize_with_parents(&cwd.join(value)) == Path::new(&n.path)
    };
    let mut matched = doc.nodes.values().filter(|n| match &selector {
        FamilySelector::Current => repo.worktree_root.as_deref() == Some(Path::new(&n.path)),
        FamilySelector::Id(v) => &n.id == v,
        FamilySelector::Branch(v) => n.branch.as_ref() == Some(v),
        FamilySelector::Path(v) => path_match(v, n),
        FamilySelector::Bare(v) => &n.id == v || n.branch.as_ref() == Some(v) || path_match(v, n),
    });
    let n = matched
        .next()
        .ok_or_else(|| invalid(format!("unknown selector {text}")))?;
    if matched.next().is_some() {
        return Err(invalid(format!(
            "ambiguous selector {text}; use id:, path:, or branch:"
        )));
    }
    Ok(n)
}
pub(crate) fn children<'a>(d: &'a FamilyDocument, id: Option<&str>) -> Vec<&'a FamilyNode> {
    let mut nodes: Vec<_> = d
        .nodes
        .values()
        .filter(|n| n.parent_id.as_deref() == id)
        .collect();
    // IDs are canonical decimal strings without leading zeros.
    nodes.sort_by(|a, b| a.id.len().cmp(&b.id.len()).then_with(|| a.id.cmp(&b.id)));
    nodes
}
pub(crate) fn lineage<'a>(d: &'a FamilyDocument, mut n: &'a FamilyNode) -> Vec<&'a FamilyNode> {
    let mut chain = vec![n];
    while let Some(p) = &n.parent_id {
        n = &d.nodes[p];
        chain.push(n)
    }
    chain.reverse();
    chain
}
/// In preorder, with one flag per ancestor edge (last sibling at this level).
pub(crate) fn preorder<'a>(
    d: &'a FamilyDocument,
    root: Option<&'a FamilyNode>,
) -> Vec<(&'a FamilyNode, Vec<bool>)> {
    let mut stack: Vec<_> = root
        .map(|n| vec![n])
        .unwrap_or_else(|| children(d, None))
        .into_iter()
        .rev()
        .map(|n| (n, vec![]))
        .collect();
    let mut out = vec![];
    while let Some((n, legs)) = stack.pop() {
        let kids = children(d, Some(&n.id));
        let len = kids.len();
        for (i, c) in kids.into_iter().enumerate().rev() {
            let mut next = legs.clone();
            next.push(i + 1 == len);
            stack.push((c, next))
        }
        out.push((n, legs))
    }
    out
}
pub(crate) fn encode(s: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"._~/-".contains(&b) {
            out.push(b as char)
        } else {
            out.push(char::from(b'%'));
            out.push(char::from(HEX[usize::from(b >> 4)]));
            out.push(char::from(HEX[usize::from(b & 15)]));
        }
    }
    out
}
pub(crate) fn prefix(legs: &[bool], plain: bool) -> String {
    let mut p = String::new();
    if let Some((end, anc)) = legs.split_last() {
        for last in anc {
            p.push_str(if *last {
                "   "
            } else if plain {
                "|  "
            } else {
                "│  "
            })
        }
        p.push_str(match (plain, end) {
            (true, true) => "`- ",
            (true, false) => "|- ",
            (false, true) => "└─ ",
            _ => "├─ ",
        })
    }
    p
}
#[derive(Serialize)]
pub(crate) struct Row<'a> {
    id: &'a str,
    parent: Option<&'a str>,
    depth: usize,
    slot: Option<u32>,
    state: &'static str,
    ahead: Option<u32>,
    locks: Option<usize>,
    path: &'a str,
}
impl<'a> Row<'a> {
    pub(crate) fn new(
        repo: &RepoContext,
        d: &FamilyDocument,
        n: &'a FamilyNode,
        depth: usize,
    ) -> Self {
        let path = Path::new(&n.path);
        let observe = |args: &[&str]| {
            repo.git(path, args)
                .ok()
                .filter(|out| out.success)
                .map(|o| o.stdout)
        };
        let state = match observe(&["--no-optional-locks", "ls-files", "-u", "-z"]) {
            Some(v) if !v.is_empty() => "conflict",
            None => "unknown",
            _ => match observe(&[
                "--no-optional-locks",
                "status",
                "--porcelain",
                "-z",
                "-uall",
            ]) {
                Some(v) if v.is_empty() => "clean",
                Some(_) => "dirty",
                None => "unknown",
            },
        };
        let ahead = n
            .parent_id
            .as_ref()
            .and_then(|id| d.nodes[id].branch.as_ref())
            .and_then(|b| {
                repo.git_checked(
                    path,
                    &[
                        "rev-list",
                        "--count",
                        &format!("refs/heads/{b}..HEAD"),
                        "--",
                    ],
                )
                .ok()?
                .parse()
                .ok()
            });
        let admin = if n.git_id == "primary" {
            repo.git_common_dir.clone()
        } else {
            repo.git_common_dir.join(&n.git_id)
        };
        let locks = lock_guard::inspect(&[(path, &admin)], Duration::ZERO)
            .ok()
            .filter(|r| r.coverage == lock_guard::Coverage::CompleteForProbe)
            .map(|r| r.holders.len() + r.hard_blockers.len());
        Self {
            id: &n.id,
            parent: n.parent_id.as_deref(),
            depth,
            slot: crate::resolve_effective_port_slot(
                repo,
                &crate::selector::unlocked_slot_map(repo),
                path,
            ),
            state,
            ahead,
            locks,
            path: &n.path,
        }
    }
    pub(crate) fn human(&self, branch: Option<&str>, is_primary: bool) -> String {
        let mut details = Vec::new();
        if is_primary {
            details.push("primary".to_owned());
        }
        if let Some(slot) = self.slot {
            details.push(format!("slot {slot}"));
        }
        details.push(self.state.to_owned());
        if let Some(ahead) = self.ahead.filter(|n| *n > 0) {
            details.push(format!("+{ahead} ahead"));
        }
        if let Some(locks) = self.locks.filter(|n| *n > 0) {
            details.push(crate::display::count_noun(locks, "lock", "locks"));
        }
        crate::display::safe_text(&format!(
            "{}  {} ({})  {}",
            self.id,
            branch.unwrap_or("detached"),
            details.join(", "),
            self.path
        ))
    }
    pub(crate) fn text(&self, tsv: bool) -> String {
        let vals = [
            self.id.into(),
            self.parent.unwrap_or("-").into(),
            self.depth.to_string(),
            self.slot.map_or_else(|| "-".into(), |s| s.to_string()),
            self.state.into(),
            self.ahead.map_or_else(|| "-".into(), |x| x.to_string()),
            self.locks.map_or_else(|| "-".into(), |x| x.to_string()),
            encode(self.path),
        ];
        if tsv {
            return vals.join("\t");
        }
        [
            "id", "parent", "depth", "slot", "state", "ahead", "locks", "path",
        ]
        .into_iter()
        .zip(vals)
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(" ")
    }
}
