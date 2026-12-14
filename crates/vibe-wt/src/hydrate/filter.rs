specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::*;
use std::{ffi::OsStr, fs::Metadata, io::ErrorKind};
use vibe_reflink::{is_symlink_or_junction as link, link_tree};

pub(crate) fn discover_hydration_candidates(
    repo: &RepoContext,
    src: &Path,
    dst: &Path,
    cfg: &ResolvedConfig,
    trees: &[PathBuf],
    paths: &ProtectionManifest,
) -> WtResult<(Vec<PathBuf>, Vec<PathBuf>)> {
    let root = canonicalize_with_parents(src);
    let nested: Vec<_> = trees
        .iter()
        .map(|p| canonicalize_with_parents(p))
        .filter(|p| p != &root && p.starts_with(&root))
        .collect();
    let found = discover_worktreeinclude_entries(repo, src, trees)?;
    let mut items: BTreeSet<_> = found.into_iter().collect();
    for rule in &cfg.hydrate {
        let rel = PathBuf::from(rule.path.trim_end_matches('/'));
        if !contains_glob_meta(&rule.path)
            && !is_excluded_rel_path(&rel, &root, &nested)
            && fs::symlink_metadata(src.join(&rel)).is_ok()
        {
            items.insert(rel);
        }
    }
    let filtered = protected::candidates(repo, src, dst, items, paths, &nested)?;
    Ok((filtered.into_iter().collect(), nested))
}
fn metadata(p: &Path) -> WtResult<Option<Metadata>> {
    match fs::symlink_metadata(p) {
        Ok(m) => Ok(Some(m)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(WtError::io(p, e)),
    }
}
fn is_excluded_entry(path: &Path, name: &OsStr, m: &Metadata, nested: &[PathBuf]) -> bool {
    let builtin = |n: &OsStr| n.to_str().is_some_and(|s| BUILTIN_EXCLUDES.contains(&s));
    let blocked = |p: &Path| p.iter().any(builtin);
    let inside = |p: &Path| nested.iter().any(|n| p.starts_with(n));
    if builtin(name) || (!nested.is_empty() && inside(&canonicalize_with_parents(path))) {
        return true;
    }
    if !link(m) {
        return false;
    }
    let mut cur = path.to_owned();
    for _ in 1..40 {
        let Ok(raw) = fs::read_link(&cur) else {
            return true;
        };
        if blocked(&raw) {
            return true;
        }
        cur = cur.parent().unwrap_or(Path::new(".")).join(raw);
        let resolved = canonicalize_with_parents(&cur);
        if blocked(&cur) || blocked(&resolved) || inside(&resolved) {
            return true;
        }
        match metadata(&cur) {
            Ok(Some(m)) if link(&m) => continue,
            other => return other.is_err(),
        }
    }
    true
}
pub(super) fn ensure_real_dest_dir_chain(root: &Path, rel: &Path, force: bool) -> WtResult<bool> {
    let mut cur = root.to_owned();
    for c in rel.components() {
        let Component::Normal(part) = c else { continue };
        cur.push(part);
        if let Some(m) = metadata(&cur)? {
            if m.is_dir() && !link(&m) {
                continue;
            }
            if !force {
                return Ok(false);
            }
            match m.is_dir() {
                true => fs::remove_dir(&cur),
                false => fs::remove_file(&cur),
            }
            .map_err(|e| WtError::io(&cur, e))?;
        }
        fs::create_dir(&cur).map_err(|e| WtError::io(&cur, e))?;
    }
    Ok(true)
}
fn writable(dst: &Path, existing: Option<&Metadata>, force: bool) -> WtResult<bool> {
    let Some(m) = existing else { return Ok(true) };
    if force && m.is_dir() && !link(m) {
        return Err(WtError::io(dst, ErrorKind::IsADirectory.into()));
    }
    Ok(force)
}
// A false visitor result prunes a subtree; None stops the scan.
fn walk(
    root: &Path,
    nested: &[PathBuf],
    mut visit: impl FnMut(&Path, bool, bool, &Metadata) -> WtResult<Option<bool>>,
) -> WtResult<bool> {
    let mut stack = vec![root.to_owned()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).map_err(|e| WtError::io(&dir, e))? {
            let p = entry.map_err(|e| WtError::io(&dir, e))?.path();
            let Some(m) = metadata(&p)? else { continue };
            let excluded = is_excluded_entry(&p, p.file_name().unwrap_or_default(), &m, nested);
            let real = m.is_dir() && !link(&m);
            match visit(&p, real, excluded, &m)? {
                None => return Ok(true),
                Some(true) if real => stack.push(p),
                _ => {}
            }
        }
    }
    Ok(false)
}
pub(super) fn has_excluded_descendant(src: &Path, nested: &[PathBuf]) -> WtResult<bool> {
    walk(src, nested, |_, _, bad, _| Ok((!bad).then_some(true)))
}
fn non_file_link(p: &Path, m: &Metadata) -> bool {
    link(m) && (m.is_dir() || !fs::metadata(p).is_ok_and(|t| t.is_file()))
}
fn has_non_file_symlink_descendant(src: &Path, nested: &[PathBuf]) -> WtResult<bool> {
    walk(src, nested, |p, _, _, m| {
        Ok((!non_file_link(p, m)).then_some(true))
    })
}
struct LinkSkips<'a> {
    display: DisplayPolicy,
    mode: LinkMode,
    nested: &'a [PathBuf],
    skipped: &'a mut Vec<SkippedDirSymlink>,
}
impl LinkSkips<'_> {
    fn record(&mut self, p: &Path, rel: &Path, m: &Metadata) -> bool {
        let mode = self.mode;
        if mode == LinkMode::Symlink
            || !non_file_link(p, m)
            || p.file_name()
                .and_then(OsStr::to_str)
                .is_some_and(|s| BUILTIN_EXCLUDES.contains(&s))
            || self
                .nested
                .iter()
                .any(|n| canonicalize_with_parents(p).starts_with(n))
        {
            return false;
        }
        let target = fs::read_link(p).unwrap_or_default();
        if !matches!(self.display, DisplayPolicy::Quiet | DisplayPolicy::Json) {
            eprintln!(
                "vwt warning: skipped directory symlink '{}' -> '{}' in {mode} mode so builds here cannot overwrite a shared target; your build system will create a fresh '{}' directory automatically (to share via symlink deliberately, set `mode = \"symlink\"` in `.vwt.toml` or run `vwt init --link-mode symlink --force`)",
                rel.display(),
                target.display(),
                rel.display()
            );
        }
        self.skipped.push(SkippedDirSymlink {
            rel_path: rel.to_owned(),
            target,
            mode,
        });
        true
    }
}
fn hydrate_filtered_dir(
    root: &Path,
    rel: &Path,
    src: &Path,
    opts: LinkOptions,
    nested: &[PathBuf],
    cache: &CapabilityCache,
    skips: &mut LinkSkips<'_>,
) -> WtResult<CopyStats> {
    let mut stats = CopyStats::default();
    let force = opts.force_overwrite;
    if !ensure_real_dest_dir_chain(root, rel, force)? {
        stats.skipped += 1;
        return Ok(stats);
    }
    walk(src, nested, |p, dir, excluded, m| {
        let suffix = p.strip_prefix(src).map_err(|_| WtError::InvalidInput {
            field: "hydration".into(),
            reason: format!("entry outside source directory: {}", p.display()),
        })?;
        let child = rel.join(suffix);
        if !skips.record(p, &child, m) && !excluded {
            if dir {
                return ensure_real_dest_dir_chain(root, &child, force).map(Some);
            }
            let dst = root.join(child);
            if writable(&dst, metadata(&dst)?.as_ref(), force)? {
                stats.merge(link_tree(p, &dst, opts, cache)?);
                return Ok(Some(false));
            }
        }
        stats.skipped += 1;
        Ok(Some(false))
    })?;
    Ok(stats)
}
#[allow(clippy::too_many_arguments)]
pub(super) fn materialize_candidate(
    source: &Path,
    root: &Path,
    rel: &Path,
    m: &Metadata,
    mode: LinkMode,
    force: bool,
    nested: &[PathBuf],
    cache: &CapabilityCache,
    display: DisplayPolicy,
    skipped: &mut Vec<SkippedDirSymlink>,
) -> WtResult<(CopyStats, u64)> {
    let skip = Ok((
        CopyStats {
            skipped: 1,
            ..Default::default()
        },
        0,
    ));
    let parent = rel.parent().unwrap_or(Path::new(""));
    if !ensure_real_dest_dir_chain(root, parent, force)? {
        return skip;
    }
    let src = source.join(rel);
    let mut skips = LinkSkips {
        display,
        mode,
        nested,
        skipped,
    };
    if skips.record(&src, rel, m)
        || is_excluded_entry(&src, rel.file_name().unwrap_or_default(), m, nested)
    {
        return skip;
    }
    let opts = LinkOptions::with_link_mode(mode)
        .with_force_overwrite(force)
        .with_tolerate_vanished(true);
    let dst = root.join(rel);
    let existing = metadata(&dst)?;
    let dir = m.is_dir() && !link(m);
    let merge = mode != LinkMode::Symlink && existing.is_some();
    if dir
        && (merge
            || has_excluded_descendant(&src, nested)?
            || (mode != LinkMode::Symlink && has_non_file_symlink_descendant(&src, nested)?))
    {
        let stats = hydrate_filtered_dir(root, rel, &src, opts, nested, cache, &mut skips)?;
        return Ok((stats, 0));
    }
    if !writable(&dst, existing.as_ref(), force)? {
        return skip;
    }
    if !dir {
        return Ok((link_tree(&src, &dst, opts, cache)?, 0));
    }
    let sink = (mode != LinkMode::Symlink).then(|| LiveCopy::new(display));
    let mut run = TreeRun::default();
    run.progress = sink.as_ref().map(|s| s as &dyn ProgressSink);
    let summary = link_tree_with(&src, &dst, opts, cache, &run)?;
    drop(sink);
    let k = summary.known;
    if mode != LinkMode::Symlink && !matches!(display, DisplayPolicy::Quiet | DisplayPolicy::Json) {
        display
            .progress(
                &format!(
                    "{}: cloned {}, hardlinked {}, copied {} ({} B)",
                    rel.display(),
                    k.reflinked_files,
                    k.hardlinked_files,
                    k.copied_files,
                    k.bytes
                ),
                None,
            )
            .finish(State::Done);
    }
    Ok((k, summary.cloned_trees))
}
