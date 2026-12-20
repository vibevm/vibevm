#![deny(unsafe_code)]
//! Project HEAD-to-disk selections into HEAD-to-index coordinates.
use super::*;
use crate::git_client::*;
use index_lock::RealIndexLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartialLayers {
    pub residual_index: ShelfEntryKind,
    pub residual_work: ShelfEntryKind,
    pub original_index: ShelfEntryKind,
    pub original_work: ShelfEntryKind,
}
impl PartialLayers {
    pub(super) fn verify(&self, dir: &Path) -> WtResult<()> {
        for item in [
            &self.residual_index,
            &self.residual_work,
            &self.original_index,
            &self.original_work,
        ] {
            if !matches!(item, ShelfEntryKind::RegularFile { .. }) {
                return Err(invalid("invalid partial layer"));
            }
            blob(dir, item)?;
        }
        Ok(())
    }
}

pub(super) fn check_busy(root: &Path) -> WtResult<()> {
    let mut name = index_lock::index_path(root)?.into_os_string();
    name.push(".lock");
    let path = PathBuf::from(name);
    if meta(&path)?.is_some() {
        return Err(WtError::GitIndexLocked { path });
    }
    Ok(())
}
pub(super) fn lock(root: &Path) -> WtResult<RealIndexLock> {
    RealIndexLock::acquire(root).map_err(|err| match err {
        WtError::SafetyGate { gate, path, .. } if gate == "git-index-locked" => {
            WtError::GitIndexLocked { path }
        }
        other => other,
    })
}
fn start(h: &RawHunk) -> usize {
    h.old_start - usize::from(h.old_count != 0)
}
fn overlaps(a: &RawHunk, b: &RawHunk) -> bool {
    if a.old_count == 0 || b.old_count == 0 {
        return start(a) == start(b);
    }
    start(a) < start(b) + b.old_count && start(b) < start(a) + a.old_count
}
// Never guess at a line projection if a second edit rewrote the staged span.
fn project(
    stage: &[RawHunk],
    work: &[RawHunk],
    picks: &[HunkSelection],
) -> WtResult<Vec<HunkSelection>> {
    let mut result = vec![];
    for h in stage {
        let mut chosen = None;
        let mut skipped = false;
        for w in work.iter().filter(|w| overlaps(h, w)) {
            let Some(pick) = picks.iter().find(|p| p.hunk_index == w.hunk_index) else {
                skipped = true;
                continue;
            };
            if pick.lines.is_some()
                && (start(h) != start(w)
                    || h.lines
                        .iter()
                        .map(|l| (&l.kind, &l.raw_bytes))
                        .ne(w.lines.iter().map(|l| (&l.kind, &l.raw_bytes))))
            {
                return Err(invalid(
                    "ambiguous staged line selection; select the whole hunk",
                ));
            }
            chosen = Some(HunkSelection {
                hunk_index: h.hunk_index,
                lines: pick.lines.clone(),
            });
        }
        if let Some(s) = chosen {
            if skipped {
                return Err(invalid("staged hunk spans selected and unselected edits"));
            }
            result.push(s);
        }
    }
    Ok(result)
}
#[allow(clippy::too_many_arguments)]
pub(super) fn capture_partial(
    repo: &RepoContext,
    root: &Path,
    dir: &Path,
    next: &Path,
    m: &mut ShelfManifest,
    path: &str,
    base: &Tree,
    index: &Tree,
    disk: &(ShelfEntryKind, Vec<u8>),
    a: &[u8],
    b: &[u8],
    hunks: &[RawHunk],
    picks: &[HunkSelection],
    clear: bool,
) -> WtResult<(ShelfEntryKind, Vec<u8>)> {
    let (Some((base_mode, _)), Some((mode, _))) = (base.get(path), index.get(path)) else {
        return Err(invalid(
            "partial selection requires an existing base and index file",
        ));
    };
    if !matches!(mode.as_str(), "100644" | "100755") || disk.1 != b {
        return Err(invalid("invalid or changed partial file"));
    }
    let (_, i) = tree_bytes(root, index.get(path), None)?;
    if i.contains(&0) || i.len() > RAW_HUNK_HARD_BYTES {
        return Err(invalid("unsupported partial index blob"));
    }
    let staged = canonical_hunks(repo, root, a, &i)?;
    let selected = project(&staged, hunks, picks)?;
    let saved_i = synthesize_partial_bytes(a, &i, &staged, &selected)?;
    let rest_i = synthesize_reverted_bytes(a, &i, &staged, &selected)?;
    let saved_w = synthesize_partial_bytes(a, b, hunks, picks)?;
    let rest_w = synthesize_reverted_bytes(a, b, hunks, picks)?;
    let work_mode = entry_mode(&disk.0).ok_or_else(|| invalid("missing partial file"))?;
    let layers = PartialLayers {
        original_index: put(dir, mode, &i)?,
        original_work: put(dir, work_mode, b)?,
        residual_index: put(dir, mode, &rest_i)?,
        residual_work: put(dir, work_mode, &rest_w)?,
    };
    if saved_i != a {
        m.staged_entries.push(ShelfLayerEntry {
            path: path.into(),
            entry: put(dir, base_mode, &saved_i)?,
        });
    }
    m.working_entries.push(ShelfLayerEntry {
        path: path.into(),
        entry: put(dir, base_mode, &saved_w)?,
    });
    if clear && rest_i != i {
        let file = dir
            .join("blobs")
            .join(hash(&layers.residual_index).unwrap());
        let oid = line(&checked(
            root,
            None,
            None,
            &[
                "hash-object",
                "-w",
                "--no-filters",
                file.to_str().ok_or_else(|| invalid("temporary path"))?,
            ],
        )?)?;
        restore::apply_index(root, next, path, Some(&(mode.clone(), oid)), None)?;
    }
    let kind = layers.residual_work.clone();
    m.partial_layers.insert(path.into(), layers);
    Ok((kind, rest_w))
}

// A line selection may split a single replacement or insertion. Git cannot
// merge adjacent complementary fragments against HEAD, so use the precise
// residual as ancestor when the destination still contains that residual.
pub(super) fn merge_inputs(
    root: &Path,
    m: &ShelfManifest,
    dir: &Path,
    tmp: &Path,
    iso: Option<(&Path, &Path)>,
    current: &Tree,
    saved: &str,
    index: bool,
) -> WtResult<(String, String)> {
    let mut bases = vec![];
    let mut originals = vec![];
    for (path, l) in &m.partial_layers {
        let (residual, original) = if index {
            (&l.residual_index, &l.original_index)
        } else {
            (&l.residual_work, &l.original_work)
        };
        let (kind, _) = tree_bytes(root, current.get(path), iso)?;
        if &kind == residual || &kind == original {
            bases.push(ShelfLayerEntry {
                path: path.clone(),
                entry: residual.clone(),
            });
            originals.push(ShelfLayerEntry {
                path: path.clone(),
                entry: original.clone(),
            });
        }
    }
    if bases.is_empty() {
        return Ok((m.base_oid.clone(), saved.into()));
    }
    Ok((
        restore::layer_tree(
            root,
            &m.base_oid,
            &bases,
            dir,
            &tmp.join(format!("base-{index}")),
            iso,
        )?,
        restore::layer_tree(
            root,
            saved,
            &originals,
            dir,
            &tmp.join(format!("original-{index}")),
            iso,
        )?,
    ))
}
