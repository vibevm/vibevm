//! Git-only override identity and explicitly requested local boot pointers.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-OVERRIDE-BINDING");
use super::{Observation, bindings, status};
#[path = "stealth_cleanup.rs"]
mod cleanup;
use anyhow::{Context, Result, bail, ensure};
pub use cleanup::{cleanup_worktree_stealth_artifacts, has_managed_redirects};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
};
use vibe_safefs::{ExternalStore, Project};

const NAMES: [&str; 5] = [
    "CLAUDE.local.md",
    "AGENTS.override.md",
    "AGENTS.md",
    "QWEN.md",
    "GEMINI.md",
];
const HEADER: &str = "<!-- VIBE MANAGED STEALTH REDIRECT -->\n";
const BEGIN: &str = "# BEGIN VIBE STEALTH EXCLUDE\n";
const END: &str = "# END VIBE STEALTH EXCLUDE\n";
const CREATED: &str = "# exclude created by vibe\n";
const CAP: usize = 1024 * 1024;

fn git(dir: &Path, args: &[&str]) -> Result<Output> {
    let mut cmd = Command::new("git");
    // The explicit target, not a parent Git process's repository/index, selects authority.
    for key in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_COMMON_DIR",
        "GIT_INDEX_FILE",
    ] {
        cmd.env_remove(key);
    }
    cmd.current_dir(dir)
        .args(args)
        .output()
        .context("cannot run Git; install git and select a local repository")
}
fn git_path(dir: &Path, flag: &str) -> Result<PathBuf> {
    let out = git(dir, &["rev-parse", "--path-format=absolute", flag])?;
    ensure!(
        out.status.success(),
        "git rev-parse {flag} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let path = std::str::from_utf8(&out.stdout)?
        .strip_suffix('\n')
        .context("invalid Git path output")?;
    #[cfg(windows)]
    let path = path.strip_suffix('\r').unwrap_or(path);
    ensure!(Path::new(path).is_absolute(), "expected absolute Git path");
    Ok(Path::new(path).canonicalize()?)
}
/// A normal or bare repository and its optional selected worktree.
pub struct Repository {
    pub common: PathBuf,
    pub top: Option<PathBuf>,
}
impl Repository {
    pub fn discover(path: &Path) -> Result<Self> {
        let common = git_path(path, "--git-common-dir")?;
        let bare = git(path, &["rev-parse", "--is-bare-repository"])?;
        ensure!(bare.status.success(), "Git identity unavailable");
        let top = if bare.stdout.starts_with(b"true") {
            None
        } else {
            Some(git_path(path, "--show-toplevel")?)
        };
        Ok(Self { common, top })
    }
    pub fn identity(&self) -> Result<bindings::Identity> {
        Ok(bindings::Identity {
            kind: "git".into(),
            root: self
                .common
                .to_str()
                .context("Git path must be UTF-8")?
                .into(),
            node: ".".into(),
        })
    }
    pub fn selected_dir(&self) -> &Path {
        self.top.as_deref().unwrap_or(&self.common)
    }
    /// A settings store inside either the worktree or the shared Git database is not external.
    pub fn verify_settings(&self, settings: &Path) -> Result<()> {
        ExternalStore::open_existing_disjoint(settings, &Project::open(&self.common)?)?;
        ExternalStore::open_existing_disjoint(settings, &Project::open(self.selected_dir())?)?;
        Ok(())
    }
}
/// Return the enabled, initialized override project root; never creates settings or boot files.
pub fn resolve_stealth_override_for_path(
    settings_root: &Path,
    target_path: &Path,
) -> Result<Option<PathBuf>> {
    let repo = Repository::discover(target_path)?;
    repo.verify_settings(settings_root)?;
    let Some(store) =
        ExternalStore::open_existing_disjoint(settings_root, &Project::open(repo.selected_dir())?)?
    else {
        return Ok(None);
    };
    let identity = repo.identity()?;
    let mapping = bindings::read(&store)?;
    let Some(row) = mapping
        .bindings
        .iter()
        .find(|row| row.stealth == Some(true) && row.enabled && row.identities.contains(&identity))
    else {
        return Ok(None);
    };
    let root = bindings::resolve_override_root(settings_root, row)?;
    // An external stealth root must remain disjoint from both the target checkout and its Git DB.
    ExternalStore::open_existing_disjoint(&root, &Project::open(&repo.common)?)?;
    ExternalStore::open_existing_disjoint(&root, &Project::open(repo.selected_dir())?)?;
    ensure!(
        matches!(status(&root), Observation::Initialized { .. }),
        "bound stealth override is unavailable; restore {}",
        root.display()
    );
    Ok(Some(root))
}

#[derive(Default, Serialize)]
pub struct LocalReport {
    pub created: Vec<String>,
    pub removed: Vec<String>,
    pub skipped_tracked: Vec<String>,
    pub skipped_unmanaged: Vec<String>,
}

fn tracked(top: &Path, name: &str) -> Result<bool> {
    let out = git(top, &["ls-files", "--error-unmatch", "--", name])?;
    match out.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => bail!(
            "cannot verify Git index for {name}: {}",
            String::from_utf8_lossy(&out.stderr)
        ),
    }
}

/// One section per worktree within a shared block: cleaning one worktree must not expose another's pointers.
fn rewrite_exclude(old: &[u8], key: &str, names: &[&str], absent: bool) -> Result<Vec<u8>> {
    let mut result = Vec::new();
    let mut groups = std::collections::BTreeMap::<String, Vec<&str>>::new();
    let mut inside = false;
    let mut seen = false;
    let mut created = absent;
    let mut owner = None;
    for line in old.split_inclusive(|c| *c == b'\n') {
        let trimmed = line.strip_suffix(b"\n").unwrap_or(line);
        let trimmed = trimmed.strip_suffix(b"\r").unwrap_or(trimmed);
        if trimmed == BEGIN.trim_end().as_bytes() {
            ensure!(!seen, "duplicate Vibe exclude block; inspect info/exclude");
            inside = true;
            seen = true;
        } else if trimmed == END.trim_end().as_bytes() {
            ensure!(
                inside,
                "unmatched Vibe exclude marker; inspect info/exclude"
            );
            inside = false;
        } else if !inside {
            result.extend(line);
        } else {
            let line = std::str::from_utf8(trimmed)?;
            if line == CREATED.trim_end() {
                created = true;
            } else if let Some(id) = line.strip_prefix("# worktree ") {
                ensure!(
                    id.len() == 64
                        && id.bytes().all(|b| b.is_ascii_hexdigit())
                        && !groups.contains_key(id),
                    "invalid Vibe exclude owner"
                );
                owner = Some(id);
                groups.insert(id.to_owned(), vec![]);
            } else {
                let name = line
                    .strip_prefix('/')
                    .filter(|n| NAMES.contains(n))
                    .context("foreign content inside Vibe exclude block; inspect info/exclude")?;
                groups
                    .get_mut(owner.context("missing Vibe exclude owner")?)
                    .context("invalid exclude block")?
                    .push(name);
            }
        }
    }
    ensure!(
        !inside,
        "unterminated Vibe exclude block; inspect info/exclude"
    );
    if names.is_empty() {
        groups.remove(key);
    } else {
        groups.insert(key.to_owned(), names.to_vec());
    }
    if groups.is_empty() {
        return Ok(result);
    }
    let mut block = String::from(BEGIN);
    if created {
        block.push_str(CREATED);
    }
    for (id, names) in groups {
        block.push_str(&format!("# worktree {id}\n"));
        for name in names {
            block.push_str(&format!("/{name}\n"));
        }
    }
    block.push_str(END);
    let mut bytes = block.into_bytes();
    bytes.extend(result);
    Ok(bytes)
}
#[cfg(test)]
fn exclude(repo: &Repository, top: &Path, names: &[&str]) -> Result<()> {
    let db = Project::open(&repo.common)?;
    let info = match db.dir_if_present(&["info"])? {
        Some(info) => info,
        None if names.is_empty() => return Ok(()),
        None => db.dir(&["info"], true)?,
    };
    let _lock = info.lock(".vibe-stealth-exclude.lock")?;
    exclude_locked(repo, top, names)
}
fn exclude_locked(repo: &Repository, top: &Path, names: &[&str]) -> Result<()> {
    let db = Project::open(&repo.common)?;
    let parent = db.root_dir()?;
    let info = match parent.open_child_checked("info")? {
        Some(dir) => dir,
        None if names.is_empty() => return Ok(()),
        None => parent.ensure_child("info")?,
    };
    let proof = db.inspect_file_in(&info, "exclude")?;
    let old = db.read_file_snapshot_bounded_in(&info, "exclude", CAP)?;
    let bytes = old.as_ref().map_or(&[][..], |v| v.bytes.as_slice());
    let key = exclude_owner_key_from_canonical(top);
    let new = rewrite_exclude(bytes, &key, names, old.is_none())?;
    if new == bytes {
        return Ok(());
    }
    if let Some(snapshot) = old.as_ref() {
        ensure!(
            db.read_file_snapshot_bounded_in(&info, "exclude", CAP)?
                .is_some_and(|s| s.identity == snapshot.identity && s.bytes == snapshot.bytes),
            "info/exclude changed; retry"
        );
        if new.is_empty() && bytes.starts_with(format!("{BEGIN}{CREATED}").as_bytes()) {
            db.remove_file_proved_in(&info, "exclude", &proof.context("exclude changed")?.0)?;
        } else {
            db.write_atomic_in_with_mode(&info, "exclude", &new, snapshot.unix_mode)?;
        }
    } else {
        db.publish_new_in(&info, "exclude", &new)?;
    }
    Ok(())
}
/// Render the self-contained Vibe-managed stealth boot redirect for `<root>`.
///
/// Works for both classic `STATIC`/`INDEX.md` stealth projects (default after
/// `vibe init --stealth`) and prompt-template (`SYSTEM.md` / `AGENT-LANE.md`)
/// projects, explicitly anchoring every relative path to `<root>/`.
pub fn render_stealth_redirect(root: &Path, target_root: Option<&Path>) -> String {
    let boot = root.join("vibevm/vibespecs/boot");
    let details = redirect_details(root, target_root);
    format!(
        "{HEADER}# Stealth VibeVM Session Boot\n\n{details}\n\
         This repository is bound to an out-of-tree VibeVM project at:\n\
         `{root}`\n\n\
         Before starting work, read its boot lane in order (pure file-reading — nothing to execute):\n\
         1. If `{static_xml}` or `{static_md}` exists, read it in full.\n\
         2. Read `{index}` and then every file it lists, resolving relative paths against `{root}/` (skip any row whose `when` condition does not hold).\n\
         3. If `{system}` or `{agent_lane}` also exists, read those as well.\n\
         4. Edit source files in this repository; treat `{vibedeps}` as generated materializations (never hand-edit them or lowered mirrors).\n",
        root = root.display(),
        static_xml = boot.join("STATIC.xml").display(),
        static_md = boot.join("STATIC.md").display(),
        index = boot.join("INDEX.md").display(),
        system = boot.join("SYSTEM.md").display(),
        agent_lane = boot.join("AGENT-LANE.md").display(),
        vibedeps = root.join("vibevm/vibedeps").display(),
    )
}

/// Materialize or remove Vibe-owned files in this worktree only. Caller serializes binding operations.
pub fn materialize(repo: &Repository, root: &Path, remove: bool) -> Result<LocalReport> {
    materialize_protected(repo, root, remove, &[])
}
/// Preserve explicitly protected transferred files even when their header is managed.
pub fn materialize_protected(
    repo: &Repository,
    root: &Path,
    remove: bool,
    protected_names: &[&str],
) -> Result<LocalReport> {
    let top = repo
        .top
        .as_deref()
        .context("bare repository has no working tree; pass --path <linked-worktree>")?;
    let db = Project::open(&repo.common)?;
    let info = db.dir(&["info"], true)?;
    let _exclude_lock = info.lock(".vibe-stealth-exclude.lock")?;
    let project = Project::open(top)?;
    let dir = project.root_dir()?;
    let mut report = LocalReport::default();
    let mut names = Vec::new();
    let mut missing = Vec::new();
    let mut stale = Vec::new();
    let desired = render_stealth_redirect(root, Some(top));
    for name in NAMES {
        if protected_names.contains(&name) {
            report.skipped_unmanaged.push(name.into());
            continue;
        }
        if tracked(top, name)? {
            report.skipped_tracked.push(name.into());
            continue;
        }
        let proof = project.inspect_file_in(&dir, name)?;
        if let Some((proof, size)) = proof {
            let snapshot = (size <= CAP as u64)
                .then(|| project.read_file_snapshot_bounded_in(&dir, name, CAP))
                .transpose()?
                .flatten();
            let Some(snapshot) = snapshot.filter(|s| s.bytes.starts_with(HEADER.as_bytes())) else {
                report.skipped_unmanaged.push(name.into());
                continue;
            };
            if remove {
                ensure!(!tracked(top, name)?, "{name} became tracked");
                project.remove_file_proved_in(&dir, name, &proof)?;
                report.removed.push(name.into());
            } else if snapshot.bytes != desired.as_bytes() {
                stale.push(name);
            }
        } else {
            missing.push(name);
        }
        names.push(name);
    }
    exclude_locked(repo, top, if remove { &[] } else { &names })?;
    if !remove {
        for name in missing {
            ensure!(
                !tracked(top, name)?
                    && git(top, &["check-ignore", "-q", "--", name])?
                        .status
                        .success(),
                "{name} is tracked or not ignored; inspect repository ignore rules"
            );
            project.publish_new_in(&dir, name, desired.as_bytes())?;
            report.created.push(name.into());
        }
        for name in stale {
            ensure!(
                !tracked(top, name)?
                    && git(top, &["check-ignore", "-q", "--", name])?
                        .status
                        .success(),
                "{name} is tracked or not ignored; inspect repository ignore rules"
            );
            project.write_atomic_in(&dir, name, desired.as_bytes())?;
            report.created.push(name.into());
        }
    }
    Ok(report)
}

/// Stable owner identity, including after the checkout has been deleted.
pub fn exclude_owner_key_from_canonical(canonical_target: &Path) -> String {
    format!(
        "{:x}",
        Sha256::digest(canonical_target.as_os_str().as_encoded_bytes())
    )
}
/// Stable private mirror key, without touching the checkout.
pub fn checkout_key_from_canonical(canonical_target: &Path) -> String {
    exclude_owner_key_from_canonical(canonical_target)[..16].to_owned()
}
/// Resolve an existing checkout before deriving its private mirror key.
pub fn checkout_key(existing_target: &Path) -> Result<String> {
    Ok(checkout_key_from_canonical(
        &existing_target.canonicalize()?,
    ))
}
fn redirect_details(root: &Path, target: Option<&Path>) -> String {
    use vibe_core::manifest::{Manifest, ProcessMode, SourceAnchor, dialect_rows};
    let manifest = Project::open(root)
        .ok()
        .and_then(|p| p.read_source_bytes_bounded("vibe.toml", CAP).ok().flatten())
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .and_then(|text| Manifest::parse_str(&text).ok());
    let mode = manifest
        .as_ref()
        .and_then(|m| m.project.as_ref())
        .and_then(|p| p.process_mode)
        .or_else(|| {
            manifest.as_ref().and_then(|m| {
                dialect_rows(m)
                    .first()
                    .and_then(|(_, d)| match d.dialect.as_str() {
                        "openspec" => Some(ProcessMode::OpenSpec),
                        "speckit" => Some(ProcessMode::SpecKit),
                        _ => None,
                    })
            })
        });
    let label = match mode {
        Some(ProcessMode::VibeSdd) => "VibeSDD",
        Some(ProcessMode::OpenSpec) => "OpenSpec + VibeVM Extensions",
        Some(ProcessMode::SpecKit) => "SpecKit + VibeVM Extensions",
        _ => "VibeVM Classic",
    };
    let mut text = format!(
        "Process Mode: {label}\nVibe project root: `{}`\n",
        root.display()
    );
    if let Some(target) = target {
        text.push_str(&format!("Active source checkout: `{}`\n", target.display()));
    }
    if let Some(manifest) = manifest {
        for (row, source) in dialect_rows(&manifest) {
            let overlay = row.anchor() == SourceAnchor::Target;
            let place = if overlay { target } else { Some(root) };
            let kind = if overlay {
                "Overlay Stealth"
            } else {
                "Isolated Stealth"
            };
            text.push_str(&format!(
                "\nDialect {}/{} ({kind}): ",
                source.dialect, source.edition
            ));
            if let Some(place) = place {
                let dirs = if source.dialect == "speckit" {
                    format!(
                        "`{}/specs/` and `{}/.specify/`",
                        place.display(),
                        place.display()
                    )
                } else {
                    format!("`{}/openspec/`", place.display())
                };
                text.push_str(&format!(
                    "all dialect specs and changes live under {dirs}. "
                ));
            } else {
                text.push_str(
                    "a bound active source checkout is required; do not guess another worktree. ",
                );
            }
            if overlay {
                text.push_str(&format!("Edit dialect files in THIS active source checkout; NEVER create openspec/ or specs/ inside `{}`, and never touch another worktree’s specs. Lowered mirrors are cached privately under `{}/.vibe/mirrors/`.\n", root.display(), root.display()));
            } else {
                text.push_str(&format!("Create, edit, and read all dialect files there — NEVER create openspec/ or specs/ inside the source repository. Run vibe change / vibe check with --path `{}` (or directly from the source repo).\n", root.display()));
            }
        }
    }
    text
}

#[cfg(test)]
#[path = "stealth_tests.rs"]
mod tests;
