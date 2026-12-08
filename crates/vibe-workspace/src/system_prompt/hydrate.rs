//! Transfer a witnessed root-node prompt without re-rendering its published bytes.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use super::{
    CheckRequest, LaneSource, NotTracked, check_node_prompt, compose_agent_lane, compose_error,
    sha256_hex,
};
use crate::{WorkspaceError, safe_file};
use std::{
    fs,
    path::{Component, Path, PathBuf},
};
use vibe_core::{layout, manifest::Manifest};
use vibe_reflink::{CapabilityCache, LinkMode, LinkOptions, link_file};
use vibe_wire::generated::system_prompt_meta as wire;

/// Counts only files published into the destination, not pre-existing equal files.
#[derive(Default, Debug, serde::Serialize)]
pub struct PrefixHydrationReport {
    pub hydrated_files: u64,
    pub reflinked_files: u64,
    pub copied_files: u64,
    pub needs_rebuild: bool,
}

fn stale() -> PrefixHydrationReport {
    PrefixHydrationReport {
        needs_rebuild: true,
        ..Default::default()
    }
}
fn error(e: impl std::fmt::Display) -> WorkspaceError {
    compose_error("worktree prompt hydration", e.to_string())
}

// Validate every component, including dangling links. Never traverse another
// checkout through an artifact, input witness, or directory named by a sidecar.
fn guarded(root: &Path, rel: &Path) -> Result<PathBuf, WorkspaceError> {
    let mut path = root.to_path_buf();
    if rel.as_os_str().is_empty() {
        return Err(error("empty relative artifact path"));
    }
    for component in rel.components() {
        let Component::Normal(name) = component else {
            return Err(error(format!(
                "not a project-relative path: {}",
                rel.display()
            )));
        };
        path.push(name);
        match fs::symlink_metadata(&path) {
            Ok(m) if vibe_reflink::is_symlink_or_junction(&m) => {
                return Err(error(format!("refusing symlink: {}", path.display())));
            }
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(error(e)),
            _ => {}
        }
    }
    Ok(path)
}
fn read(root: &Path, rel: &Path) -> Result<Option<Vec<u8>>, WorkspaceError> {
    safe_file::read_optional(&guarded(root, rel)?).map_err(error)
}
fn local_files(root: &Path, rel: &Path, files: &mut Vec<PathBuf>) -> Result<(), WorkspaceError> {
    let path = guarded(root, rel)?;
    if !path.try_exists().map_err(error)? {
        return Ok(());
    }
    for entry in fs::read_dir(path).map_err(error)? {
        let entry = entry.map_err(error)?;
        let child = rel.join(entry.file_name());
        let ty = entry.file_type().map_err(error)?;
        if ty.is_file() {
            files.push(child);
        } else if ty.is_dir() {
            local_files(root, &child, files)?;
        } else {
            return Err(error(format!(
                "refusing non-regular local input: {}",
                child.display()
            )));
        }
    }
    Ok(())
}

/// Reuse the published prefix only if the source passes the ordinary prompt
/// check, target inputs match, and the published lane matches target band U.
/// Missing or stale artifacts never cause a partial prefix to be published.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub fn hydrate_boot_prefix(
    src_root: &Path,
    dst_root: &Path,
    link_mode: LinkMode,
    cache: &mut CapabilityCache,
) -> Result<PrefixHydrationReport, WorkspaceError> {
    let boot = layout::current_boot_dir();
    let artifacts = [
        layout::SYSTEM_MD,
        layout::SYSTEM_META_JSON,
        layout::AGENT_LANE_MD,
    ]
    .map(|n| boot.join(n));
    let Some(meta_bytes) = read(src_root, &artifacts[1])? else {
        return Ok(stale());
    };
    let Ok(meta) = serde_json::from_slice::<wire::SystemPromptMeta>(&meta_bytes) else {
        return Ok(stale());
    };
    if meta.protocol != super::SIDECAR_PROTOCOL || meta.node != "." {
        return Ok(stale());
    }
    let mut inputs = vec![
        Manifest::FILENAME.into(),
        "vibe.lock".into(),
        boot.join("INDEX.md"),
        boot.join("STATIC.xml"),
        boot.join("STATIC.md"),
        layout::current_boot_system_template(),
    ];
    inputs.extend(meta.inputs.iter().map(|i| PathBuf::from(&i.path)));
    inputs.sort();
    inputs.dedup();
    for input in inputs {
        if read(src_root, &input)? != read(dst_root, &input)? {
            return Ok(stale());
        }
    }
    if !guarded(src_root, Path::new(Manifest::FILENAME))?.is_file() {
        return Ok(stale());
    }
    let manifest = Manifest::read(src_root.join(Manifest::FILENAME)).map_err(error)?;
    let check = check_node_prompt(&CheckRequest {
        node_rel: ".",
        node_dir: src_root,
        workspace_root: src_root,
        manifest: &manifest,
        model_window: None,
        session_os: None,
        tracked: &NotTracked,
    })?;
    if !check.opted_in
        || !check.verdict.is_equal()
        || check.system.sha256.as_deref() != Some(&meta.prefix_sha256)
        || check.system.len != Some(meta.prefix_len as usize)
        || check.meta.sha256.as_deref() != Some(&sha256_hex(&meta_bytes))
    {
        return Ok(stale());
    }
    let local = boot.join("local");
    let lane_paths = meta
        .inputs
        .iter()
        .filter(|i| i.role == wire::Role::Lane)
        .map(|i| i.path.as_str())
        .chain(
            meta.continuation
                .iter()
                .filter(|r| r.band == wire::Band::Unconditional)
                .map(|r| r.path.as_str()),
        );
    let mut bodies = Vec::new();
    for path in lane_paths {
        let rel = Path::new(path);
        let bytes = match read(dst_root, rel)? {
            None if rel.starts_with(&local) => read(src_root, rel)?,
            value => value,
        };
        let Some(bytes) = bytes else {
            return Ok(stale());
        };
        bodies.push((path, bytes));
    }
    let sources: Vec<_> = bodies
        .iter()
        .map(|(path, bytes)| LaneSource { path, bytes })
        .collect();
    let lane = compose_agent_lane(&meta.node_id, &sources)?;
    if check.lane.sha256.as_deref() != Some(&lane.sha256) {
        return Ok(stale());
    }

    let mut files = artifacts.to_vec();
    local_files(src_root, &local, &mut files)?;
    // Stage before publishing: a donor modified after validation must not
    // leak changed bytes. Generated files must never share mutable inodes.
    let mode = match link_mode {
        LinkMode::Hardlink | LinkMode::Symlink => LinkMode::Copy,
        mode => mode,
    };
    let stage = tempfile::tempdir_in(dst_root).map_err(error)?;
    let mut planned = Vec::new();
    let mut report = PrefixHydrationReport::default();
    for rel in files {
        let src = guarded(src_root, &rel)?;
        let dst = guarded(dst_root, &rel)?;
        let staged = stage.path().join(&rel);
        let stats =
            link_file(&src, &staged, LinkOptions::with_link_mode(mode), cache).map_err(error)?;
        let bytes = fs::read(&staged).map_err(error)?;
        if (rel == artifacts[0] && sha256_hex(&bytes) != meta.prefix_sha256)
            || (rel == artifacts[1] && bytes != meta_bytes)
            || (rel == artifacts[2] && bytes != lane.bytes)
            || bodies
                .iter()
                .any(|(path, body)| Path::new(path) == rel && *body != bytes)
        {
            return Ok(stale());
        }
        if let Some(existing) = read(dst_root, &rel)? {
            if existing == bytes {
                continue;
            }
            if rel.starts_with(&local) {
                return Ok(stale());
            }
        }
        planned.push((staged, dst));
        report.hydrated_files += 1;
        report.reflinked_files += stats.reflinked_files;
        report.copied_files += stats.copied_files;
    }
    for (staged, dst) in planned {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(error)?;
        }
        fs::rename(staged, dst).map_err(error)?;
    }
    Ok(report)
}
