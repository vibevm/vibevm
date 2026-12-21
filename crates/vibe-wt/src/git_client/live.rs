#![deny(unsafe_code)]
//! One live checkout projection shared by list selection, mutation and status.
use super::{
    hunk_key::{Base, HunkKey, ObjectFormat},
    *,
};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct Live {
    pub id: String,
    pub paths: Vec<String>,
    pub keys: Vec<HunkKey>,
    pub work: BTreeMap<String, Vec<HunkKey>>,
    staged: BTreeMap<String, Vec<HunkKey>>,
    unstaged: BTreeMap<String, Vec<HunkKey>>,
    pub store: ChangelistStore,
    pub view: PlaceChangelists,
}
fn base(oid: &str) -> WtResult<Base> {
    if oid.is_empty() {
        return Ok(Base::Absent);
    }
    let algorithm = match oid.len() {
        40 => ObjectFormat::Sha1,
        64 => ObjectFormat::Sha256,
        _ => return Err(invalid("bad blob id")),
    };
    let oid = oid
        .as_bytes()
        .chunks_exact(2)
        .map(|p| u8::from_str_radix(std::str::from_utf8(p).map_err(invalid)?, 16).map_err(invalid))
        .collect::<WtResult<_>>()?;
    Ok(Base::Blob { algorithm, oid })
}
pub(super) fn keys(
    path: &str,
    oid: &str,
    a: &[u8],
    b: &[u8],
    hunks: &[RawHunk],
) -> WtResult<Vec<HunkKey>> {
    let mut headers = String::new();
    for h in hunks {
        headers.push_str(&format!(
            "@@ -{},{} +{},{} @@\n",
            h.old_start, h.old_count, h.new_start, h.new_count
        ));
    }
    HunkKey::from_u0(path.as_bytes(), base(oid)?, headers.as_bytes(), a, b)
}
fn oid(repo: &RepoContext, root: &Path, spec: &str) -> WtResult<String> {
    let r = repo.git(
        root,
        &[
            "--no-optional-locks",
            "rev-parse",
            "--verify",
            "--quiet",
            spec,
        ],
    )?;
    Ok(if r.success {
        r.stdout_trimmed()
    } else {
        String::new()
    })
}
impl Live {
    pub fn inspect(repo: &RepoContext, root: &Path, tree: &ChangeTree) -> WtResult<Self> {
        Self::inspect_index(repo, root, tree, None)
    }
    pub(super) fn inspect_index(
        repo: &RepoContext,
        root: &Path,
        tree: &ChangeTree,
        index: Option<&Path>,
    ) -> WtResult<Self> {
        let family = crate::family::FamilyStore::new(&repo.git_common_dir).read()?;
        let place = family.places.values().find(|p| Path::new(&p.path) == root);
        let id =
            place_id::resolve_place_id(root, &repo.git_common_dir, place.map(|p| p.id.as_str()));
        let store = ChangelistStore::new(&repo.git_common_dir);
        let view = store.checkout_place(&id, root, false)?;
        let mut live = Self {
            id,
            store,
            view,
            paths: vec![],
            keys: vec![],
            work: BTreeMap::new(),
            staged: BTreeMap::new(),
            unstaged: BTreeMap::new(),
        };
        let head = oid(repo, root, "HEAD")?;
        for e in &tree.entries {
            if !matches!(
                e.kind,
                ChangeKind::Staged
                    | ChangeKind::Modified
                    | ChangeKind::Added
                    | ChangeKind::Deleted
                    | ChangeKind::Renamed
            ) {
                continue;
            }
            let path = &e.rel_path;
            live.paths.push(path.clone());
            if e.is_symlink
                || e.is_submodule
                || e.is_dir
                || e.size_bytes.is_some_and(|s| s > RAW_HUNK_HARD_BYTES as u64)
            {
                continue;
            }
            let (a, b, h) = match inspect_raw_hunks(
                repo,
                root,
                (!head.is_empty()).then_some("HEAD"),
                e.old_path.as_deref(),
                path,
            ) {
                Ok(v) => v,
                Err(WtError::InvalidInput { reason, .. }) if reason.contains("exceeds") => continue,
                Err(err) => return Err(err),
            };
            if a.contains(&0) || b.contains(&0) {
                continue;
            }
            let old = oid(
                repo,
                root,
                &format!("HEAD:{}", e.old_path.as_ref().unwrap_or(path)),
            )?;
            let w = keys(path, &old, &a, &b, &h)?;
            live.keys.extend(w.iter().cloned());
            if e.staged {
                let idx = if let Some(index) = index {
                    staging_op::read_entry(root, index, path)?
                        .map(|e| e.oid)
                        .unwrap_or_default()
                } else {
                    oid(repo, root, &format!(":{path}"))?
                };
                let i = if idx.is_empty() {
                    vec![]
                } else {
                    let size = git(repo, root, &["cat-file", "-s", &idx])?;
                    if std::str::from_utf8(&size)
                        .map_err(invalid)?
                        .trim()
                        .parse::<usize>()
                        .map_err(invalid)?
                        > RAW_HUNK_HARD_BYTES
                    {
                        continue;
                    }
                    git(repo, root, &["cat-file", "blob", &idx])?
                };
                let s = keys(
                    path,
                    &old,
                    &a,
                    &i,
                    &patch_synth::canonical_hunks(repo, root, &a, &i)?,
                )?;
                live.keys
                    .extend(s.iter().filter(|k| !w.contains(k)).cloned());
                live.staged.insert(path.clone(), s);
                if e.unstaged {
                    live.unstaged.insert(
                        path.clone(),
                        keys(
                            path,
                            &idx,
                            &i,
                            &b,
                            &patch_synth::canonical_hunks(repo, root, &i, &b)?,
                        )?,
                    );
                }
            } else {
                live.unstaged.insert(path.clone(), w.clone());
            }
            live.work.insert(path.clone(), w);
        }
        live.view.reconcile(&live.paths, &live.keys)?;
        Ok(live)
    }
    pub fn persist(&self, root: &Path) -> WtResult<PlaceChangelists> {
        self.store.checkout_place(&self.id, root, true)?;
        self.store
            .reconcile_place_after_write(&self.id, &self.paths, &self.keys)
    }
    pub fn selected(
        &self,
        name: Option<&str>,
        selection: &mut SelectionSet,
    ) -> WtResult<Vec<String>> {
        let id = match name {
            Some(n) => resolve_list_id(&self.view, n)
                .ok_or_else(|| invalid(format!("unknown changelist: {n}")))?,
            None => &self.view.active_id,
        };
        let list = self
            .view
            .lists
            .iter()
            .find(|l| l.id == id)
            .ok_or_else(|| invalid("missing list"))?;
        let mut paths = list.paths.clone();
        for (path, keys) in &self.work {
            let owned: Vec<_> = keys
                .iter()
                .enumerate()
                .filter(|(_, k)| list.hunks.contains(k))
                .collect();
            if owned.is_empty() {
                continue;
            }
            if owned.len() == keys.len() {
                paths.push(path.clone());
            } else {
                for (i, _) in owned {
                    selection.select_hunk(
                        path,
                        HunkSelection {
                            hunk_index: i,
                            lines: None,
                        },
                    );
                }
            }
        }
        if list
            .hunks
            .iter()
            .any(|k| !self.work.values().any(|v| v.contains(k)))
        {
            return Err(invalid(
                "staged version differs from working changes; use exact index or an explicit selector",
            ));
        }
        Ok(paths)
    }
    pub fn files(&self, tree: &ChangeTree) -> Vec<serde_json::Value> {
        tree.entries
            .iter()
            .filter(|e| !matches!(e.kind, ChangeKind::IgnoredCache | ChangeKind::IgnoredOwn))
            .map(|entry| {
                let path = &entry.rel_path;
                let rows = |map: &BTreeMap<String, Vec<HunkKey>>| {
                    map.get(path)
                        .into_iter()
                        .flatten()
                        .enumerate()
                        .map(|(i, key)| {
                            let owner = self
                                .view
                                .lists
                                .iter()
                                .find(|list| list.hunks.contains(key))
                                .map(|list| &list.id);
                            let staged = self.staged.get(path).is_some_and(|s| s.contains(key));
                            json!({"number":i+1,"hunk_key":key,"list_id":owner,"staged":staged})
                        })
                        .collect::<Vec<_>>()
                };
                json!({"path":path,"kind":format!("{:?}",entry.kind),
                "staged":entry.staged,"unstaged":entry.unstaged,
                "hunks":rows(&self.work),"head_index":rows(&self.staged),
                "index_work":rows(&self.unstaged)})
            })
            .collect()
    }
}
pub(crate) fn reconcile_after_write(repo: &RepoContext, root: &Path) -> WtResult<()> {
    let tree = ChangeTree::inspect(repo, root)?;
    Live::inspect(repo, root, &tree)?.persist(root)?;
    Ok(())
}
impl Changelist {
    pub fn owned_paths(&self) -> BTreeSet<String> {
        self.paths
            .iter()
            .cloned()
            .chain(
                self.hunks
                    .iter()
                    .filter_map(|k| String::from_utf8(k.path.clone()).ok()),
            )
            .collect()
    }
}
