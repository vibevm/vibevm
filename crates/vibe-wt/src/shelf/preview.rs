specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;

pub(crate) fn list_shelves_newest_first(common_dir: &Path) -> WtResult<Vec<ShelfManifest>> {
    without_preview_writes(|| {
        let store = ShelfStore::new(common_dir);
        let dir = store.shelves_dir();
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(WtError::io(&dir, e)),
        };
        let mut shelves = vec![];
        for entry in entries {
            let entry = entry.map_err(|e| WtError::io(&dir, e))?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if !name.starts_with('.')
                && id(&name).is_ok()
                && entry
                    .file_type()
                    .map_err(|e| WtError::io(entry.path(), e))?
                    .is_dir()
            {
                shelves.push(store.read_manifest(&name)?);
            }
        }
        shelves.sort_by(|a, b| (b.created_at_ms, &b.shelf_id).cmp(&(a.created_at_ms, &a.shelf_id)));
        Ok(shelves)
    })
}

/// Resolve a one-based list position, full ID, or unique ID prefix.
/// ```
/// let _ = vibe_wt::shelf::resolve_shelf_selector;
/// ```
pub fn resolve_shelf_selector(common_dir: &Path, selector: &str) -> WtResult<String> {
    without_preview_writes(|| {
        let shelves = list_shelves_newest_first(common_dir)?;
        let digits = selector.strip_prefix('#').unwrap_or(selector);
        if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            return digits
                .parse::<usize>()
                .ok()
                .and_then(|n| n.checked_sub(1))
                .and_then(|i| shelves.get(i))
                .map(|s| s.shelf_id.clone())
                .ok_or_else(|| invalid("shelf number out of range"));
        }
        id(selector)?;
        if shelves.iter().any(|s| s.shelf_id == selector) {
            return Ok(selector.to_owned());
        }
        let mut matches = shelves
            .into_iter()
            .filter(|s| s.shelf_id.starts_with(selector));
        let first = matches.next().ok_or_else(|| invalid("unknown shelf"))?;
        if matches.next().is_some() {
            return Err(invalid("ambiguous shelf prefix"));
        }
        Ok(first.shelf_id)
    })
}

// A bounded suffix LCS gives a shortest edit script. Merge touching context windows.
fn unified(path: &str, old: &[u8], new: &[u8]) -> String {
    const LARGE: &str = "[diff too large]";
    if old.len().saturating_add(new.len()) > 8_000_000
        || old.iter().chain(new).filter(|&&b| b == b'\n').count() > 200_000
    {
        return LARGE.into();
    }
    let (a, b) = (String::from_utf8_lossy(old), String::from_utf8_lossy(new));
    let a: Vec<_> = a.split_inclusive('\n').collect();
    let b: Vec<_> = b.split_inclusive('\n').collect();
    let width = b.len() + 1;
    let cells = (a.len() + 1).saturating_mul(width);
    if cells > 8_000_000 {
        return LARGE.into();
    }
    let mut lcs = vec![0u32; cells];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            let k = i * width + j;
            lcs[k] = if a[i] == b[j] {
                1 + lcs[k + width + 1]
            } else {
                lcs[k + 1].max(lcs[k + width])
            };
        }
    }
    let mut rows = vec![];
    let mut windows: Vec<std::ops::Range<usize>> = vec![];
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        let k = i * width + j;
        let (prefix, line) = if i < a.len() && j < b.len() && a[i] == b[j] {
            (' ', a[i])
        } else if j == b.len() || (i < a.len() && lcs[k + width] >= lcs[k + 1]) {
            ('-', a[i])
        } else {
            ('+', b[j])
        };
        let pos = rows.len();
        if prefix != ' ' {
            let window = pos.saturating_sub(3)..pos + 4;
            if let Some(last) = windows.last_mut().filter(|w| w.end >= window.start) {
                last.end = window.end
            } else {
                windows.push(window)
            }
        }
        rows.push((i, j, prefix, line));
        i += usize::from(prefix != '+');
        j += usize::from(prefix != '-');
    }
    let mut out = format!("--- a/{path}\n+++ b/{path}\n");
    for w in windows {
        let (i, j, _, _) = rows[w.start];
        let (x, y) = rows.get(w.end).map_or((a.len(), b.len()), |r| (r.0, r.1));
        out.push_str(&format!(
            "@@ -{},{} +{},{} @@\n",
            i + usize::from(x > i),
            x - i,
            j + usize::from(y > j),
            y - j
        ));
        for &(_, _, prefix, line) in &rows[w.start..w.end.min(rows.len())] {
            out.push(prefix);
            out.push_str(line);
            if !line.ends_with('\n') {
                out.push_str("\n\\ No newline at end of file\n")
            }
        }
    }
    out
}
/// Inspect saved payloads without creating locks, metadata, or Git objects.
/// ```
/// let _ = vibe_wt::shelf::inspect_shelf_preview;
/// ```
pub fn inspect_shelf_preview(common_dir: &Path, shelf_id: &str) -> WtResult<Vec<ShelfPreviewFile>> {
    let store = ShelfStore::new(common_dir);
    let m = store.read_manifest(shelf_id)?;
    let dir = store.shelves_dir().join(shelf_id);
    let base = tree(common_dir, &m.base_oid, None)?;
    let mut out = vec![];
    for (layer, entries) in [
        ("staged", &m.staged_entries),
        ("working", &m.working_entries),
        ("untracked", &m.untracked_entries),
    ] {
        for e in entries {
            let diff_text =
                if crate::ops_trash::is_protected_secret_or_config_path(Path::new(&e.path)) {
                    "[protected]".into()
                } else {
                    let b = blob(&dir, &e.entry)?;
                    let (_, a) = tree_bytes(common_dir, base.get(&e.path), None)?;
                    if a.contains(&0) || b.contains(&0) {
                        "[binary]".into()
                    } else {
                        without_preview_writes(|| Ok(unified(&e.path, &a, &b)))?
                    }
                };
            out.push(ShelfPreviewFile {
                rel_path: e.path.clone(),
                layer: layer.into(),
                diff_text,
                hunk_summary: m.partial_hunk_notes.get(&e.path).cloned(),
            });
        }
    }
    Ok(out)
}
