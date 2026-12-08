//! Worktree hydration powered by `.worktreeinclude` 3-pass `git ls-files -z`
//! overlap resolution, built-in excludes, and `vibe-reflink` per-rule linking.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

mod hints;
pub(crate) use hints::report_fallback;

use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use crate::display::{DisplayPolicy, State};
use glob::Pattern;
use vibe_reflink::{
    CapabilityCache, CopyProgress, CopyStats, LinkMode, LinkOptions, ProgressSink, TreeRun,
    link_file, link_tree_with,
};

struct LiveCopy {
    #[cfg(feature = "tui")]
    bar: Option<indicatif::ProgressBar>,
}
impl LiveCopy {
    fn new(policy: DisplayPolicy) -> Self {
        #[cfg(not(feature = "tui"))]
        let _ = policy;
        Self {
            #[cfg(feature = "tui")]
            bar: policy
                .allows_prompt()
                .then(indicatif::ProgressBar::new_spinner),
        }
    }
}
impl ProgressSink for LiveCopy {
    fn update(&self, p: CopyProgress) {
        #[cfg(not(feature = "tui"))]
        let _ = p;
        #[cfg(feature = "tui")]
        if let Some(b) = &self.bar {
            b.set_message(format!("reflink {} · hardlink {} · copied {} ({} bytes written) · {} known logical bytes · {} opaque trees", p.reflinked_files, p.hardlinked_files, p.copied_files, p.copied_bytes_written, p.logical_bytes_done, p.cloned_trees));
            b.tick();
        }
    }
}
impl Drop for LiveCopy {
    fn drop(&mut self) {
        #[cfg(feature = "tui")]
        if let Some(b) = &self.bar {
            b.finish_and_clear();
        }
    }
}

use crate::config::{HydrateRule, ResolvedConfig};
use crate::error::{WtError, WtResult};
use crate::git::{RepoContext, canonicalize_with_parents};

/// Built-in top-level directory names that are NEVER hydrated between worktrees.
pub const BUILTIN_EXCLUDES: [&str; 5] = [".git", ".hg", ".jj", ".svn", ".worktrees"];

/// Per-entry hydration result recording which [`LinkMode`] and [`CopyStats`] applied.
///
/// ```
/// use std::path::PathBuf;
/// use vibe_reflink::{CopyStats, LinkMode};
/// use vibe_wt::hydrate::HydrateEntryReport;
///
/// let entry = HydrateEntryReport {
///     rel_path: PathBuf::from(".env"),
///     mode: LinkMode::Copy,
///     stats: CopyStats::default(),
/// };
/// assert_eq!(entry.mode, LinkMode::Copy);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct HydrateEntryReport {
    /// Relative path hydrated from source worktree to destination worktree.
    pub rel_path: PathBuf,
    /// Effective [`LinkMode`] used for this entry.
    pub mode: LinkMode,
    /// Statistics returned by `vibe-reflink`.
    pub stats: CopyStats,
}

/// Aggregated summary of a worktree hydration pass.
///
/// ```
/// use vibe_wt::hydrate::HydrateReport;
///
/// let report = HydrateReport::default();
/// assert!(report.entries.is_empty());
/// assert_eq!(report.totals.files, 0);
/// ```
#[derive(Debug, Default, Clone, PartialEq, Eq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct HydrateReport {
    /// Individual hydrated entries in deterministic sorted order.
    pub entries: Vec<HydrateEntryReport>,
    /// Summed [`CopyStats`] across all hydrated entries.
    pub totals: CopyStats,
    /// Number of opaque directory clones, excluded from known file and byte counts.
    pub cloned_trees: u64,
}

/// Discover gitignored entries selected by `.worktreeinclude` using 3-pass
/// `git ls-files -z` overlap semantics.
///
/// - **Pass 1** (`--others --ignored --exclude-standard --directory -z`): collects
///   top-level gitignored files and collapsed gitignored directories.
/// - **Pass 2** (`--others --ignored --exclude-from=.worktreeinclude --directory -z`):
///   collects untracked entries matching `.worktreeinclude`. Direct intersection
///   `Pass 1 ∩ Pass 2` captures top-level/tracked-subdir ignored files (`.env`,
///   `app/.env`) and whole ignored directories (`target/`) without descending
///   into unrelated ignored dirs like `node_modules/`.
/// - **Pass 3** (path-scoped `.worktreeinclude` patterns containing an internal
///   `/` plus negations): allows explicit nested rules such as `.cache/types/`
///   inside a gitignored `.cache/` directory while preventing bare `.env` from
///   leaking out of `node_modules/`.
///
/// ```
/// use std::process::Command;
/// use vibe_wt::git::RepoContext;
/// use vibe_wt::hydrate::discover_worktreeinclude_entries;
///
/// let dir = tempfile::tempdir().unwrap();
/// assert!(Command::new("git").args(["init", "-q"]).current_dir(dir.path()).status().unwrap().success());
/// let repo = RepoContext::discover(dir.path()).unwrap();
/// let entries = discover_worktreeinclude_entries(&repo, dir.path(), &[]).unwrap();
/// assert!(entries.is_empty());
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn discover_worktreeinclude_entries(
    repo: &RepoContext,
    source_root: &Path,
    nested_worktrees: &[PathBuf],
) -> WtResult<Vec<PathBuf>> {
    let include_file = source_root.join(".worktreeinclude");
    if !include_file.is_file() {
        return Ok(Vec::new());
    }

    let raw_include =
        fs::read_to_string(&include_file).map_err(|err| WtError::io(&include_file, err))?;

    // Pass 1: standard gitignored entries (files + collapsed ignored directories).
    let pass1_out = repo.git(
        source_root,
        &[
            "ls-files",
            "--others",
            "--ignored",
            "--exclude-standard",
            "--directory",
            "-z",
        ],
    )?;
    if !pass1_out.success {
        return Err(WtError::Git {
            args: "ls-files --others --ignored --exclude-standard --directory -z".to_owned(),
            stderr: String::from_utf8_lossy(&pass1_out.stderr).trim().to_owned(),
            code: pass1_out.status_code,
        });
    }
    let pass1 = parse_nul_paths(&pass1_out.stdout);
    let pass1_set: BTreeSet<String> = pass1.iter().cloned().collect();
    let ignored_dirs: Vec<String> = pass1.iter().filter(|p| p.ends_with('/')).cloned().collect();

    // Pass 2: entries matching `.worktreeinclude`.
    let include_arg = format!("--exclude-from={}", include_file.to_string_lossy());
    let pass2_out = repo.git(
        source_root,
        &[
            "ls-files",
            "--others",
            "--ignored",
            &include_arg,
            "--directory",
            "-z",
        ],
    )?;
    if !pass2_out.success {
        return Err(WtError::Git {
            args: format!("ls-files --others --ignored {include_arg} --directory -z"),
            stderr: String::from_utf8_lossy(&pass2_out.stderr).trim().to_owned(),
            code: pass2_out.status_code,
        });
    }
    let pass2 = parse_nul_paths(&pass2_out.stdout);

    let mut selected: BTreeSet<String> = BTreeSet::new();
    for entry in &pass2 {
        if !pass1_set.contains(entry) {
            continue;
        }
        // When `git ls-files --directory` collapses an ignored directory solely
        // because every file inside matched a bare pattern (e.g. `.env` inside
        // `node_modules/`), verify the directory itself matches `.worktreeinclude`.
        if let Some(dir_clean) = entry.strip_suffix('/')
            && !dir_explicitly_matched(&raw_include, dir_clean)
        {
            continue;
        }
        selected.insert(entry.clone());
    }

    // Pass 3: path-scoped patterns (containing an internal `/`) targeting inside collapsed ignored dirs.
    let scoped_patterns = extract_scoped_patterns(&raw_include);
    if !scoped_patterns.is_empty() && !ignored_dirs.is_empty() {
        let mut tmp =
            tempfile::NamedTempFile::new().map_err(|err| WtError::io(source_root, err))?;
        for line in &scoped_patterns {
            writeln!(tmp, "{line}").map_err(|err| WtError::io(tmp.path(), err))?;
        }
        tmp.flush().map_err(|err| WtError::io(tmp.path(), err))?;

        let scoped_arg = format!("--exclude-from={}", tmp.path().to_string_lossy());
        let has_negation = scoped_patterns.iter().any(|p| p.starts_with('!'));
        let pass3_out = repo.git(
            source_root,
            &["ls-files", "--others", "--ignored", &scoped_arg, "-z"],
        )?;
        if pass3_out.success {
            for entry in parse_nul_paths(&pass3_out.stdout) {
                let inside_ignored_dir = ignored_dirs
                    .iter()
                    .any(|dir| entry.starts_with(dir.as_str()) && entry != *dir);
                if !inside_ignored_dir || is_covered_by_selected(&entry, &selected) {
                    continue;
                }
                if !has_negation
                    && let Some(matched_dir) =
                        highest_matched_subdir(&raw_include, &entry, &ignored_dirs)
                {
                    selected.insert(format!("{matched_dir}/"));
                } else {
                    selected.insert(entry);
                }
            }
        }
    }

    let canon_source = canonicalize_with_parents(source_root);
    let canon_nested: Vec<PathBuf> = nested_worktrees
        .iter()
        .map(|p| canonicalize_with_parents(p))
        .filter(|p| p != &canon_source && p.starts_with(&canon_source))
        .collect();

    let mut out = Vec::new();
    for raw in selected {
        let rel = PathBuf::from(raw.trim_end_matches('/'));
        if !is_excluded_rel_path(&rel, &canon_source, &canon_nested) {
            out.push(rel);
        }
    }
    Ok(out)
}

/// Hydrate entries from `source_root` into `dest_root` honoring `.worktreeinclude`,
/// built-in excludes, nested worktrees, and `.vwt.toml` per-rule [`LinkMode`] overrides.
///
/// ```
/// use std::process::Command;
/// use vibe_reflink::CapabilityCache;
/// use vibe_wt::config::ResolvedConfig;
/// use vibe_wt::git::RepoContext;
/// use vibe_wt::hydrate::hydrate_worktree;
///
/// let dir = tempfile::tempdir().unwrap();
/// let src = dir.path().join("src");
/// let dst = dir.path().join("dst");
/// std::fs::create_dir_all(&src).unwrap();
/// std::fs::create_dir_all(&dst).unwrap();
/// assert!(Command::new("git").args(["init", "-q"]).current_dir(&src).status().unwrap().success());
/// let repo = RepoContext::discover(&src).unwrap();
/// let cache = CapabilityCache::new();
/// let report = hydrate_worktree(&repo, &src, &dst, &ResolvedConfig::defaults_for(false), &[], &cache).unwrap();
/// assert!(report.entries.is_empty());
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn hydrate_worktree(
    repo: &RepoContext,
    source_root: &Path,
    dest_root: &Path,
    config: &ResolvedConfig,
    nested_worktrees: &[PathBuf],
    cache: &CapabilityCache,
) -> WtResult<HydrateReport> {
    hydrate_worktree_with_display(
        repo,
        source_root,
        dest_root,
        config,
        nested_worktrees,
        cache,
        DisplayPolicy::Quiet,
    )
}

/// Hydrate with bounded tree-copy workers and invocation-scoped progress on stderr.
/// ```
/// let _hydrate = vibe_wt::hydrate::hydrate_worktree_with_display;
/// ```
pub fn hydrate_worktree_with_display(
    repo: &RepoContext,
    source_root: &Path,
    dest_root: &Path,
    config: &ResolvedConfig,
    nested_worktrees: &[PathBuf],
    cache: &CapabilityCache,
    display: DisplayPolicy,
) -> WtResult<HydrateReport> {
    let mut candidates: BTreeSet<PathBuf> =
        discover_worktreeinclude_entries(repo, source_root, nested_worktrees)?
            .into_iter()
            .collect();

    let canon_source = canonicalize_with_parents(source_root);
    let canon_nested: Vec<PathBuf> = nested_worktrees
        .iter()
        .map(|p| canonicalize_with_parents(p))
        .filter(|p| p != &canon_source && p.starts_with(&canon_source))
        .collect();

    // Explicit non-glob `[[hydrate]]` paths that exist on disk are also hydrated.
    for rule in &config.hydrate {
        if !contains_glob_meta(&rule.path) {
            let rel = PathBuf::from(rule.path.trim_end_matches('/'));
            if !rel.as_os_str().is_empty()
                && source_root.join(&rel).exists()
                && !is_excluded_rel_path(&rel, &canon_source, &canon_nested)
            {
                candidates.insert(rel);
            }
        }
    }

    let mut report = HydrateReport::default();
    for rel in candidates {
        let src = source_root.join(&rel);
        let dst = dest_root.join(&rel);
        let meta = match fs::symlink_metadata(&src) {
            Ok(m) => m,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => return Err(WtError::io(&src, err)),
        };

        let mode = resolve_rule_mode(&rel, &config.hydrate, config.default_link_mode);
        let opts = LinkOptions::with_link_mode(mode)
            .with_force_overwrite(true)
            .with_tolerate_vanished(true);

        let stats = if meta.is_dir() {
            let sink = LiveCopy::new(display);
            let run = TreeRun {
                progress: Some(&sink),
                ..TreeRun::default()
            };
            let summary = link_tree_with(&src, &dst, opts, cache, &run)?;
            drop(sink);
            report.cloned_trees += summary.cloned_trees;
            if !matches!(display, DisplayPolicy::Quiet | DisplayPolicy::Json) {
                let k = summary.known;
                display.progress(&format!("{}: reflink {}, hardlink {}, copied {}, {} known logical bytes, {:?} ({} opaque trees)", rel.display(), k.reflinked_files, k.hardlinked_files, k.copied_files, k.bytes, summary.coverage, summary.cloned_trees), None).finish(State::Done);
            }
            summary.known
        } else {
            link_file(&src, &dst, opts, cache)?
        };
        report.totals.merge(stats);
        report.entries.push(HydrateEntryReport {
            rel_path: rel,
            mode,
            stats,
        });
    }

    Ok(report)
}

/// Resolve the effective [`LinkMode`] for `rel_path` from `.vwt.toml` `[[hydrate]]`
/// rules, falling back to `default_mode` when no rule matches.
///
/// ```
/// use std::path::Path;
/// use vibe_reflink::LinkMode;
/// use vibe_wt::config::HydrateRule;
/// use vibe_wt::hydrate::resolve_rule_mode;
///
/// let rules = vec![
///     HydrateRule { path: "node_modules".into(), mode: LinkMode::Symlink },
///     HydrateRule { path: "*.env".into(), mode: LinkMode::Copy },
/// ];
/// assert_eq!(resolve_rule_mode(Path::new("node_modules"), &rules, LinkMode::Auto), LinkMode::Symlink);
/// assert_eq!(resolve_rule_mode(Path::new("local.env"), &rules, LinkMode::Auto), LinkMode::Copy);
/// assert_eq!(resolve_rule_mode(Path::new("target"), &rules, LinkMode::Auto), LinkMode::Auto);
/// ```
#[must_use]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn resolve_rule_mode(
    rel_path: &Path,
    rules: &[HydrateRule],
    default_mode: LinkMode,
) -> LinkMode {
    let rel_norm = rel_path
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_owned();
    let mut matched = None;
    for rule in rules {
        let pat_norm = rule.path.replace('\\', "/");
        let pat_clean = pat_norm.trim_end_matches('/');
        if pat_clean == rel_norm
            || rel_norm.starts_with(&format!("{pat_clean}/"))
            || Pattern::new(pat_clean).is_ok_and(|p| p.matches(&rel_norm))
        {
            matched = Some(rule.mode);
        }
    }
    matched.unwrap_or(default_mode)
}

fn parse_nul_paths(raw: &[u8]) -> Vec<String> {
    raw.split(|&b| b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect()
}

fn extract_scoped_patterns(raw_include: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut has_positive_scoped = false;
    for line in raw_include.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let (is_neg, body) = match trimmed.strip_prefix('!') {
            Some(rest) => (true, rest),
            None => (false, trimmed),
        };
        let without_edges = body.trim_start_matches('/').trim_end_matches('/');
        if without_edges.contains('/') {
            if !is_neg {
                has_positive_scoped = true;
            }
            out.push(trimmed.to_owned());
        } else if is_neg && has_positive_scoped {
            out.push(trimmed.to_owned());
        }
    }
    if has_positive_scoped { out } else { Vec::new() }
}

fn is_covered_by_selected(entry: &str, selected: &BTreeSet<String>) -> bool {
    selected
        .iter()
        .any(|existing| existing.ends_with('/') && entry.starts_with(existing.as_str()))
}

fn is_excluded_rel_path(rel: &Path, canon_source: &Path, canon_nested: &[PathBuf]) -> bool {
    if rel.as_os_str().is_empty() {
        return true;
    }
    for comp in rel.components() {
        match comp {
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return true,
            Component::Normal(seg) => {
                let name = seg.to_string_lossy();
                if BUILTIN_EXCLUDES.iter().any(|ex| *ex == name) {
                    return true;
                }
            }
            Component::CurDir => {}
        }
    }
    let candidate = canonicalize_with_parents(&canon_source.join(rel));
    canon_nested
        .iter()
        .any(|nested| candidate == *nested || candidate.starts_with(nested))
}

fn contains_glob_meta(pattern: &str) -> bool {
    pattern.contains('*') || pattern.contains('?') || pattern.contains('[')
}

fn dir_explicitly_matched(raw_include: &str, dir_clean: &str) -> bool {
    let mut matched = false;
    for line in raw_include.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let (is_neg, body) = match trimmed.strip_prefix('!') {
            Some(rest) => (true, rest),
            None => (false, trimmed),
        };
        let without_trailing = body.trim_end_matches('/');
        let anchored = without_trailing.starts_with('/') || without_trailing.contains('/');
        let pat_str = without_trailing.trim_start_matches('/');
        if pat_str.is_empty() {
            continue;
        }
        let hits = if anchored {
            matches_path_or_prefix(pat_str, dir_clean)
        } else {
            dir_clean
                .split('/')
                .any(|seg| Pattern::new(pat_str).is_ok_and(|p| p.matches(seg)))
        };
        if hits {
            matched = !is_neg;
        }
    }
    matched
}

fn matches_path_or_prefix(pat_str: &str, dir_clean: &str) -> bool {
    let Ok(pat) = Pattern::new(pat_str) else {
        return false;
    };
    if pat.matches(dir_clean) {
        return true;
    }
    let mut prefix = String::new();
    for seg in dir_clean.split('/') {
        if !prefix.is_empty() {
            prefix.push('/');
        }
        prefix.push_str(seg);
        if pat.matches(&prefix) {
            return true;
        }
    }
    false
}

fn highest_matched_subdir(
    raw_include: &str,
    file_entry: &str,
    ignored_dirs: &[String],
) -> Option<String> {
    let mut prefix = String::new();
    let parts: Vec<&str> = file_entry.split('/').collect();
    if parts.len() < 2 {
        return None;
    }
    for seg in &parts[..parts.len() - 1] {
        if !prefix.is_empty() {
            prefix.push('/');
        }
        prefix.push_str(seg);
        let is_inside_ignored = ignored_dirs
            .iter()
            .any(|d| prefix.starts_with(d.as_str()) && format!("{prefix}/") != *d);
        if is_inside_ignored && dir_explicitly_matched(raw_include, &prefix) {
            return Some(prefix);
        }
    }
    None
}
