//! Filesystem-only snapshot; the family map lives for exactly one listing.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::DirMeta;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};
use vibe_wt::family::{FamilyDocument, FamilyStore};
#[derive(Default)]
pub(super) struct Snapshot {
    families: HashMap<PathBuf, Option<FamilyDocument>>,
}
fn read(path: &Path, cap: usize) -> Option<String> {
    let bytes = super::super::tui_store::filesystem::read_bounded(path, cap).ok()?;
    String::from_utf8(bytes).ok()
}
fn line(path: &Path) -> Option<String> {
    let s = read(path, 4096)?;
    let mut lines = s.lines();
    let first = lines.next()?.to_owned();
    (!first.is_empty() && lines.next().is_none() && !first.contains('\0')).then_some(first)
}
fn plain_dir(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !vibe_reflink::is_symlink_or_junction(&m))
}
fn topology(path: &Path) -> Option<(PathBuf, PathBuf, bool)> {
    let dot = path.join(".git");
    if plain_dir(&dot) {
        return Some((dot.clone(), dot, true));
    }
    let target = line(&dot)?;
    let admin = path
        .join(target.strip_prefix("gitdir: ")?)
        .canonicalize()
        .ok()?;
    let common = admin
        .join(line(&admin.join("commondir"))?)
        .canonicalize()
        .ok()?;
    if admin.parent() != Some(&common.join("worktrees"))
        || !plain_dir(&admin)
        || !plain_dir(&common)
        || admin
            .join(line(&admin.join("gitdir"))?)
            .canonicalize()
            .ok()?
            != dot
    {
        return None;
    }
    Some((admin, common, false))
}
fn ms(t: SystemTime) -> u64 {
    t.duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
impl Snapshot {
    #[cfg(test)]
    pub(super) fn snapshot_count(&self) -> usize {
        self.families.len()
    }
    pub fn probe(&mut self, path: &Path) -> DirMeta {
        let mut row = DirMeta {
            path: path.to_owned(),
            probed_at_unix_ms: ms(SystemTime::now()),
            dir_mtime_ms: fs::symlink_metadata(path)
                .ok()
                .and_then(|m| m.modified().ok())
                .map(ms),
            ..Default::default()
        };
        if !plain_dir(path) {
            return row;
        }
        let Ok(path) = path.canonicalize() else {
            return row;
        };
        if let Some(t) =
            read(&path.join("vibe.toml"), 65536).and_then(|s| s.parse::<toml::Table>().ok())
        {
            for kind in ["project", "package"] {
                if let Some(v) = t.get(kind)
                    && let (Some(group), Some(name)) = (
                        v.get("group").and_then(|v| v.as_str()),
                        v.get("name").and_then(|v| v.as_str()),
                    )
                {
                    row.vibe_coord = Some(format!("{group}/{name}"));
                    row.vibe_kind = Some(
                        v.get("kind")
                            .and_then(|v| v.as_str())
                            .unwrap_or(kind)
                            .into(),
                    );
                    break;
                }
            }
        }
        let Some((admin, common, primary)) = topology(&path) else {
            return row;
        };
        let Some(head) = line(&admin.join("HEAD")) else {
            return row;
        };
        let branch = if let Some(branch) = head
            .strip_prefix("ref: refs/heads/")
            .filter(|v| !v.is_empty())
        {
            branch
        } else if matches!(head.len(), 40 | 64) && head.bytes().all(|c| c.is_ascii_hexdigit()) {
            &head
        } else {
            return row;
        };
        row.worktree_branch = Some(branch.to_owned());
        row.is_primary_worktree = primary;
        row.git_common_dir = Some(common.clone());
        let doc = self
            .families
            .entry(common.clone())
            .or_insert_with(|| FamilyStore::new(&common).read().ok());
        if let Some(node) = doc.as_ref().and_then(|d| {
            d.nodes
                .values()
                .find(|n| Path::new(&n.path) == vibe_wt::strip_verbatim_prefix(&path))
        }) {
            row.family_id = Some(node.id.clone());
            row.parent_family_id = node.parent_id.clone();
            row.rainbow_slot = Some(node.rainbow_slot)
        }
        row
    }
}
