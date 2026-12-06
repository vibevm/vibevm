//! A portable bundle is checked against the destination that will receive it.

use crate::{
    error::{WorkflowErrorCode, WorkflowRefusal},
    model::StorageKind,
};
use sha2::{Digest, Sha256};
use specmark::spec;
use std::{
    collections::BTreeMap,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use vibe_core::layout;
use vibe_safefs::{FileIdentity, Pinned, Project, identity_key, paths_overlap, split_relative};

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE");

/// The exact bytes to be installed, in portable path order.
pub type Bundle = BTreeMap<String, Vec<u8>>;
type Result<T> = std::result::Result<T, WorkflowRefusal>;
fn unsafe_path() -> WorkflowRefusal {
    WorkflowErrorCode::UnsafePath.into()
}
fn safe<T, E>(r: std::result::Result<T, E>) -> Result<T> {
    r.map_err(|_| unsafe_path())
}
fn require(condition: bool) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(unsafe_path())
    }
}

/// A nonserializable authority for a single installation. Its bytes and destination cannot be replaced.
pub struct CheckedWrite<'a> {
    project: &'a Project,
    parent: &'a Pinned,
    suffix: String,
    kind: StorageKind,
    grant: Option<&'a Project>,
    bundle: Bundle,
    snapshot: Snapshot,
}
#[derive(PartialEq, Eq)]
struct Snapshot {
    directories: BTreeMap<PathBuf, FileIdentity>,
    leaves: BTreeMap<String, Option<FileIdentity>>,
    digests: BTreeMap<String, [u8; 32]>,
    git: Option<PathBuf>,
    exposure: BTreeMap<String, (bool, bool)>,
    public: bool,
}

/// Classify a destination without creating even missing parent directories. The local grant is a
/// separately opened root, never a path taken from a portable document. An empty suffix designates
/// the held directory itself.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE")]
pub fn preflight<'a>(
    project: &'a Project,
    parent: &'a Pinned,
    suffix: &str,
    kind: StorageKind,
    grant: Option<&'a Project>,
    bundle: Bundle,
) -> Result<CheckedWrite<'a>> {
    let (snapshot, _, _) = inspect(project, parent, suffix, kind, grant, &bundle)?;
    Ok(CheckedWrite {
        project,
        parent,
        suffix: suffix.into(),
        kind,
        grant,
        bundle,
        snapshot,
    })
}
impl CheckedWrite<'_> {
    pub(crate) fn bundle(&self) -> &Bundle {
        &self.bundle
    }
    /// Whether this actual destination requires the publication gate.
    pub fn is_publishable(&self) -> bool {
        self.snapshot.public
    }
    /// Sorted preview of exactly the bytes bound by the gate.
    pub fn digests(&self) -> &BTreeMap<String, [u8; 32]> {
        &self.snapshot.digests
    }
    /// Recheck immediately before entering the store's installer. Pass the newly held deepest
    /// parent and only the validated missing components. Refusal never invokes the installer.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE")]
    pub fn install<T>(
        self,
        install: impl FnOnce(Pinned, &[&str], &Bundle) -> Result<T>,
    ) -> Result<T> {
        let (now, parent, suffix) = inspect(
            self.project,
            self.parent,
            &self.suffix,
            self.kind,
            self.grant,
            &self.bundle,
        )?;
        require(now == self.snapshot)?;
        install(
            parent,
            &suffix.iter().map(String::as_str).collect::<Vec<_>>(),
            &self.bundle,
        )
    }
}

fn held(dir: &Pinned) -> Result<FileIdentity> {
    let id = safe(dir.identity())?;
    require(safe(safe(Project::open(dir.path()))?.root_identity())? == id)?;
    Ok(id)
}
fn portable_parts(relative: &str) -> Result<Vec<&str>> {
    safe(split_relative(relative))?;
    let parts: Vec<_> = relative.split('/').collect();
    require(!parts.iter().any(|p| identity_key(p) == ".git"))?;
    Ok(parts)
}
pub(crate) fn check_alias(project: &Project, parent: &Pinned, name: &str) -> Result<()> {
    let key = identity_key(name);
    require(
        !safe(project.child_names(parent))?
            .iter()
            .any(|n| n != name && identity_key(n) == key),
    )
}
fn walk(
    project: &Project,
    parts: &[&str],
    ids: &mut BTreeMap<PathBuf, FileIdentity>,
) -> Result<(Pinned, usize)> {
    let mut parent = safe(project.root_dir())?;
    for (i, name) in parts.iter().enumerate() {
        ids.insert(parent.path().into(), safe(parent.identity())?);
        check_alias(project, &parent, name)?;
        let Some(child) = safe(project.dir_if_present(&parts[..=i]))? else {
            return Ok((parent, i));
        };
        require(safe(parent.open_child(name))?.identity().ok() == Some(safe(child.identity())?))?;
        parent = child;
    }
    ids.insert(parent.path().into(), safe(parent.identity())?);
    Ok((parent, parts.len()))
}

/// Reject scan inputs even when the grant is nested below their declaring node.
fn guard_roots(destination: &Path, enclosing: &Path) -> Result<()> {
    for node in enclosing.ancestors() {
        let relative = safe(destination.strip_prefix(node))?;
        for reserved in [
            layout::vibespecs_root(),
            layout::current_specs_root(),
            layout::vibedeps_root(),
            layout::current_vibedeps_root(),
        ] {
            require(!relative.starts_with(".git") && !paths_overlap(relative, &reserved))?;
        }
        let node = safe(Project::open(node))?;
        if let Some(bytes) = safe(node.read_file_bounded("specmap.toml", 4 << 20))? {
            #[derive(serde::Deserialize, Default)]
            #[serde(default)]
            struct ScanInputs {
                spec_roots: Vec<String>,
                root_spec_docs: Vec<String>,
            }
            let config: ScanInputs = safe(toml::from_str(safe(std::str::from_utf8(&bytes))?))?;
            for path in config.spec_roots.iter().chain(&config.root_spec_docs) {
                safe(split_relative(path))?;
                require(!paths_overlap(relative, Path::new(path)))?;
            }
        }
    }
    Ok(())
}
pub(crate) fn git(dir: &Path) -> Command {
    let mut c = Command::new("git");
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("GIT_") {
            c.env_remove(k);
        }
    }
    c.env("LC_ALL", "C")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_DISCOVERY_ACROSS_FILESYSTEM", "1")
        .arg("-C")
        .arg(dir);
    c
}
fn worktree(parent: &Pinned) -> Result<Option<PathBuf>> {
    let out = safe(
        git(parent.path())
            .args(["rev-parse", "--show-toplevel"])
            .output(),
    )?;
    if !out.status.success() {
        require(
            out.status.code() == Some(128)
                && out
                    .stderr
                    .starts_with(b"fatal: not a git repository (or any of the parent directories)"),
        )?;
        // Git may report the same diagnostic for a damaged repository. Never turn
        // that uncertainty into a private destination.
        for ancestor in parent.path().ancestors() {
            let dir = safe(safe(Project::open(ancestor))?.root_dir())?;
            require(safe(dir.child_kind(".git"))?.is_none())?;
        }
        return Ok(None);
    }
    let root = PathBuf::from(
        safe(std::str::from_utf8(&out.stdout))?
            .strip_suffix('\n')
            .ok_or_else(unsafe_path)?
            .trim_end_matches('\r'),
    );
    require(parent.path().starts_with(&root))?;
    Ok(Some(root))
}
// With a directory pathspec, ls-files includes descendants. For a leaf the match must be exact.
fn exposure(root: &Path, path: &Path, directory: bool) -> Result<(bool, bool)> {
    let rel = vibe_core::machine_json_path(safe(path.strip_prefix(root))?);
    require(!rel.is_empty() && !rel.contains('\0'))?;
    let out = safe(
        git(root)
            .args(["--literal-pathspecs", "ls-files", "-z", "--", &rel])
            .output(),
    )?;
    require(out.status.success())?;
    let tracked = out.stdout.split(|b| *b == 0).any(|p| {
        p == rel.as_bytes()
            || (directory
                && p.strip_prefix(rel.as_bytes())
                    .is_some_and(|s| s.starts_with(b"/")))
    });
    // check-ignore rejects the global literal-pathspecs switch. A ./ prefix prevents magic at
    // the start; stdin otherwise takes literal filenames, including square brackets.
    let input = format!("./{rel}{}\0", if directory { "/" } else { "" });
    let mut child = safe(
        git(root)
            .args(["check-ignore", "--stdin", "-z"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn(),
    )?;
    let sent = child
        .stdin
        .take()
        .ok_or_else(unsafe_path)?
        .write_all(input.as_bytes());
    let out = safe(child.wait_with_output())?;
    safe(sent)?;
    require(matches!(out.status.code(), Some(0 | 1)))?;
    Ok((tracked, out.status.success()))
}
// Candidate inventories declare relative evidence by its exact string value, not by a
// filename substring. Every declared reference must travel with the bundle.
fn inventory(value: &toml::Value, evidence: &mut std::collections::BTreeSet<String>) -> Result<()> {
    match value {
        toml::Value::String(s) if s.starts_with("evidence/") => {
            portable_parts(s)?;
            evidence.insert(s.clone());
        }
        toml::Value::Array(items) => {
            for item in items {
                inventory(item, evidence)?;
            }
        }
        toml::Value::Table(fields) => {
            for item in fields.values() {
                inventory(item, evidence)?;
            }
        }
        _ => {}
    }
    Ok(())
}
fn declared(path: &str, evidence: &std::collections::BTreeSet<String>) -> bool {
    matches!(
        path,
        "workflow.toml"
            | "candidates.toml"
            | "commit.json"
            | "effect_manifest.json"
            | "receipt.json"
            | "execution_tree.json"
    ) || evidence.contains(path)
}
fn sensitive(text: &str) -> bool {
    if text.contains("VIBE_PRIVATE") {
        return true;
    }
    let lower = text.to_ascii_lowercase();
    if lower
        .lines()
        .any(|l| l.contains("-----begin ") && l.contains("private key-----"))
    {
        return true;
    }
    for key in ["password", "token", "api_key", "secret", "authorization"] {
        for (i, _) in lower.match_indices(key) {
            if i > 0
                && (lower.as_bytes()[i - 1].is_ascii_alphanumeric()
                    || lower.as_bytes()[i - 1] == b'_')
            {
                continue;
            }
            let rest = lower[i + key.len()..]
                .trim_start_matches(['\'', '"'])
                .trim_start();
            if let Some(value) = rest.strip_prefix(['=', ':']) {
                let value = value.trim_start();
                let value =
                    if let Some(q) = value.chars().next().filter(|c| matches!(c, '\'' | '"')) {
                        value[1..].split(q).next().unwrap_or_default()
                    } else {
                        value
                    };
                if key == "authorization" {
                    if value.split_whitespace().next() == Some("bearer") {
                        return true;
                    }
                } else if !value.is_empty() {
                    return true;
                }
            }
        }
    }
    false
}
fn inspect(
    project: &Project,
    held_parent: &Pinned,
    suffix: &str,
    kind: StorageKind,
    grant: Option<&Project>,
    bundle: &Bundle,
) -> Result<(Snapshot, Pinned, Vec<String>)> {
    let base = if kind == StorageKind::Custom {
        grant.ok_or_else(unsafe_path)?
    } else {
        project
    };
    let parent_rel = safe(held_parent.path().strip_prefix(base.root_path()))?;
    let parent_rel = vibe_core::machine_json_path(parent_rel);
    let mut parts = Vec::new();
    if !parent_rel.is_empty() {
        parts.extend(portable_parts(&parent_rel)?);
    }
    if !suffix.is_empty() {
        parts.extend(portable_parts(suffix)?);
    }
    require(match kind {
        StorageKind::Shared => matches!(parts.as_slice(), ["vibevm", "workflows", _]),
        StorageKind::Private => matches!(parts.as_slice(), [".vibe", "workflows", _]),
        StorageKind::Custom => true,
    })?;
    held(held_parent)?;
    let mut dirs = BTreeMap::new();
    let (parent, existing) = walk(base, &parts, &mut dirs)?;
    let dest = base.root_path().join(parts.join("/"));
    let enclosing = if dest == parent.path() {
        parent.path().parent().ok_or_else(unsafe_path)?
    } else {
        parent.path()
    };
    guard_roots(&dest, enclosing)?;
    require(dirs.get(held_parent.path()) == Some(&held(held_parent)?))?;
    let root = worktree(&parent)?;
    if root.is_none() {
        let g = grant.ok_or_else(unsafe_path)?;
        require(kind != StorageKind::Shared && dest.starts_with(g.root_path()))?;
        held(&safe(g.root_dir())?)?;
    }
    let mut states = BTreeMap::new();
    let root_state = if let Some(g) = &root {
        exposure(g, &dest, true)?
    } else {
        (false, true)
    };
    states.insert(String::new(), root_state);
    let public = kind == StorageKind::Shared || root_state.0 || !root_state.1;
    require(kind != StorageKind::Private || !public)?;
    require(!public || !root_state.1 || root_state.0)?;
    let mut digests = BTreeMap::new();
    let mut leaves = BTreeMap::new();
    let mut names = BTreeMap::new();
    require(!bundle.is_empty())?;
    for path in bundle.keys() {
        let relative = portable_parts(path)?;
        let mut prefix = String::new();
        for (i, p) in relative.iter().enumerate() {
            if i > 0 {
                prefix.push('/');
            }
            prefix.push_str(p);
            let info = (prefix.clone(), i + 1 == relative.len());
            require(
                names
                    .insert(vibe_safefs::path_identity_key(&prefix), info.clone())
                    .is_none_or(|old| old == info),
            )?;
        }
    }
    let secret = || WorkflowRefusal::from(WorkflowErrorCode::SecretDetected);
    let mut evidence = std::collections::BTreeSet::new();
    if let Some(bytes) = bundle.get("candidates.toml") {
        let text = std::str::from_utf8(bytes).map_err(|_| secret())?;
        inventory(&toml::from_str(text).map_err(|_| secret())?, &mut evidence)?;
        require(evidence.iter().all(|p| bundle.contains_key(p)))?;
    }
    let generation = bundle
        .get("commit.json")
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(b).ok())
        .and_then(|c| c["generation"].as_u64());
    for (path, bytes) in bundle {
        let relative = portable_parts(path)?;
        let text = std::str::from_utf8(bytes).map_err(|_| secret())?;
        if !(declared(path, &evidence) || crate::decision::effect_member(bundle, path))
            || text.contains('\0')
            || (public
                && (sensitive(text)
                    || [project.root_path(), base.root_path()].iter().any(|root| {
                        root.to_str()
                            .is_some_and(|p| p.len() > 1 && text.contains(p))
                    })))
        {
            return Err(secret());
        }
        let (name, parents) = relative.split_last().ok_or_else(unsafe_path)?;
        let mut path_parts = parts.clone();
        path_parts.extend(parents);
        let (holder, count) = walk(base, &path_parts, &mut dirs)?;
        require(worktree(&holder)? == root)?;
        let id = if count == path_parts.len() {
            check_alias(base, &holder, name)?;
            safe(base.read_file_snapshot_bounded_in(&holder, name, 16 << 20))?.map(|s| s.identity)
        } else {
            None
        };
        leaves.insert(path.clone(), id);
        if let Some(g) = &root {
            let state = exposure(g, &dest.join(path), false)?;
            require(if public {
                state.0 || !state.1
            } else {
                !state.0 && state.1
            })?;
            states.insert(path.clone(), state);
            if let Some(n) = generation
                && path != "commit.json"
            {
                let physical = format!("generations/{n}/{path}");
                let state = exposure(g, &dest.join(&physical), false)?;
                require(if public {
                    state.0 || !state.1
                } else {
                    !state.0 && state.1
                })?;
                states.insert(physical, state);
            }
        }
        digests.insert(path.clone(), Sha256::digest(bytes).into());
    }
    held(&parent)?;
    let snapshot = Snapshot {
        directories: dirs,
        leaves,
        digests,
        git: root,
        exposure: states,
        public,
    };
    Ok((
        snapshot,
        parent,
        parts[existing..].iter().map(|p| p.to_string()).collect(),
    ))
}
