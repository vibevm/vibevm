//! Filesystem-only snapshot; the family map lives for exactly one listing.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::DirMeta;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};
use vibe_wt::family::{FamilyDocument, FamilyStore};
#[cfg(test)]
thread_local! { pub(super) static FAMILY_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }
#[derive(Default)]
pub(super) struct Snapshot {
    families: HashMap<PathBuf, Result<Arc<FamilyDocument>, &'static str>>,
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
pub(super) fn plain_dir(p: &Path) -> bool {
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
    pub(super) fn family(&mut self, common: &Path) -> &Result<Arc<FamilyDocument>, &'static str> {
        self.families.entry(common.to_owned()).or_insert_with(|| {
            #[cfg(test)]
            FAMILY_READS.update(|n| n + 1);
            FamilyStore::new(common)
                .read()
                .map(Arc::new)
                .map_err(|_| "Cannot read or validate family.json")
        })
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
        let git = topology(&path);
        let local = path.join("vibe.toml");
        let manifest = if git.is_some()
            && fs::symlink_metadata(&local).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            vibe_core::settings::settings_dir()
                .filter(|p| plain_dir(p))
                .and_then(|settings| {
                    vibe_workspace::user_project::stealth::resolve_stealth_override_for_path(
                        &settings, &path,
                    )
                    .ok()
                    .flatten()
                })
                .map(|root| root.join("vibe.toml"))
        } else {
            Some(local)
        };
        if let Some(t) = manifest
            .and_then(|m| read(&m, 65536))
            .and_then(|s| s.parse::<toml::Table>().ok())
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
        let Some((admin, common, primary)) = git else {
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
        if let Some(node) = self.family(&common).as_ref().ok().and_then(|d| {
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
