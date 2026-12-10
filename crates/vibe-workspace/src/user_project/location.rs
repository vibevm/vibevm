//! Declarative out-of-tree pointer (`location.toml`) inside an override slot.
//!
//! When `<settings>/project-overrides/<id>/` contains `vibe.toml`, the override
//! project lives in-place. When `vibe.toml` is absent and `location.toml` is
//! present, `location.toml` names the real absolute project root anywhere on
//! disk — portable across Linux, macOS, and Windows without OS symlinks.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-OVERRIDE-BINDING");

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use vibe_safefs::Project;

/// Filename stored inside `<settings>/project-overrides/<id>/` for an external root.
pub const LOCATION_FILE: &str = "location.toml";
/// Wire schema version for `location.toml`.
pub const SCHEMA: u32 = 1;
const LOCATION_CAP: usize = 16 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocationPointer {
    pub schema: u32,
    pub root: String,
}

/// Resolve `<settings>/project-overrides/<id>` to either the slot itself (when
/// it holds `vibe.toml` directly) or the external root named by `location.toml`.
pub fn resolve_slot(settings: &Path, id: &str) -> Result<PathBuf> {
    let slot = settings.join("project-overrides").join(id);
    let (project, names) = super::anchor(&slot).map_err(|e| anyhow::anyhow!("{e}"))?;
    let Some(dir) = super::walk(&project, &names).map_err(|e| anyhow::anyhow!("{e}"))? else {
        return Ok(slot);
    };
    let has_manifest = project
        .inspect_file_in(&dir, super::MANIFEST_NAME)?
        .is_some();
    let has_pointer = project.inspect_file_in(&dir, LOCATION_FILE)?.is_some();
    if has_manifest && has_pointer {
        bail!(
            "override slot `{}` contains both `{}` and `{}`; remove one explicitly",
            slot.display(),
            super::MANIFEST_NAME,
            LOCATION_FILE
        );
    }
    if has_manifest || !has_pointer {
        return Ok(slot);
    }
    let snapshot = project
        .read_file_snapshot_bounded_in(&dir, LOCATION_FILE, LOCATION_CAP)?
        .context("override location pointer vanished during read")?;
    let text = std::str::from_utf8(&snapshot.bytes)
        .context("override location.toml must be valid UTF-8")?;
    let pointer = parse_pointer(text)?;
    let target = PathBuf::from(&pointer.root);
    validate_external_target(&target)?;
    Ok(target)
}

/// Parse and structurally validate a `location.toml` payload.
pub fn parse_pointer(text: &str) -> Result<LocationPointer> {
    let pointer: LocationPointer =
        toml::from_str(text).context("invalid override location.toml; restore it explicitly")?;
    ensure!(
        pointer.schema == SCHEMA,
        "unsupported override location.toml schema {}",
        pointer.schema
    );
    ensure!(
        !pointer.root.trim().is_empty() && Path::new(&pointer.root).is_absolute(),
        "override location.toml root must be an absolute path"
    );
    Ok(pointer)
}

/// Verify an external target root is absolute, SafeFS-safe (no `..`, no
/// symlinks), and does not chain another `location.toml`.
pub fn validate_external_target(target: &Path) -> Result<()> {
    let (project, names) = super::anchor(target).map_err(|e| anyhow::anyhow!("{e}"))?;
    if let Some(dir) = super::walk(&project, &names).map_err(|e| anyhow::anyhow!("{e}"))? {
        ensure!(
            project.inspect_file_in(&dir, LOCATION_FILE)?.is_none(),
            "chained override location.toml pointers are forbidden at {}",
            target.display()
        );
    }
    Ok(())
}

/// Publish `location.toml` inside an empty reserved override slot pointing to
/// `target_root`. Refuses if the slot already holds a `vibe.toml`.
pub fn write_pointer(slot_root: &Path, target_root: &Path) -> Result<()> {
    validate_external_target(target_root)?;
    let root_text = target_root
        .to_str()
        .context("external vibe-project path must be lossless UTF-8")?
        .to_owned();
    let (slot_project, slot_names) =
        super::anchor(slot_root).map_err(|e| anyhow::anyhow!("{e}"))?;
    let dir = super::walk(&slot_project, &slot_names)
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .with_context(|| format!("override slot absent at {}", slot_root.display()))?;
    ensure!(
        slot_project
            .inspect_file_in(&dir, super::MANIFEST_NAME)?
            .is_none(),
        "override slot `{}` already holds `{}`",
        slot_root.display(),
        super::MANIFEST_NAME
    );
    let payload = toml::to_string(&LocationPointer {
        schema: SCHEMA,
        root: root_text,
    })?;
    let existing = Project::open(slot_root)?;
    let pinned = existing.root_dir()?;
    if existing.inspect_file_in(&pinned, LOCATION_FILE)?.is_some() {
        existing.write_atomic_in(&pinned, LOCATION_FILE, payload.as_bytes())?;
    } else {
        existing.publish_new_in(&pinned, LOCATION_FILE, payload.as_bytes())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn resolves_embedded_slot_when_manifest_lives_in_slot() {
        let tmp = tempfile::tempdir().unwrap();
        let settings = tmp.path().canonicalize().unwrap().join("settings");
        let slot = settings.join("project-overrides").join(ID);
        std::fs::create_dir_all(&slot).unwrap();
        std::fs::write(
            slot.join("vibe.toml"),
            "[project]\nname = \"a\"\nversion = \"1.0.0\"\n",
        )
        .unwrap();
        assert_eq!(resolve_slot(&settings, ID).unwrap(), slot);
    }

    #[test]
    fn resolves_external_project_via_location_pointer() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().canonicalize().unwrap();
        let settings = base.join("settings");
        let slot = settings.join("project-overrides").join(ID);
        let external = base.join("my-stealth-specs");
        std::fs::create_dir_all(&slot).unwrap();
        std::fs::create_dir_all(&external).unwrap();
        std::fs::write(
            external.join("vibe.toml"),
            "[project]\nname = \"ext\"\nversion = \"1.0.0\"\n",
        )
        .unwrap();
        write_pointer(&slot, &external).unwrap();
        assert_eq!(resolve_slot(&settings, ID).unwrap(), external);
    }

    #[test]
    fn refuses_ambiguous_slot_and_chained_pointers() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().canonicalize().unwrap();
        let settings = base.join("settings");
        let slot = settings.join("project-overrides").join(ID);
        let external = base.join("ext");
        std::fs::create_dir_all(&slot).unwrap();
        std::fs::create_dir_all(&external).unwrap();
        write_pointer(&slot, &external).unwrap();
        std::fs::write(
            slot.join("vibe.toml"),
            "[project]\nname = \"a\"\nversion = \"1.0.0\"\n",
        )
        .unwrap();
        assert!(resolve_slot(&settings, ID).is_err());

        std::fs::remove_file(slot.join("vibe.toml")).unwrap();
        std::fs::write(
            external.join(LOCATION_FILE),
            format!("schema = 1\nroot = \"{}\"\n", base.display()),
        )
        .unwrap();
        assert!(resolve_slot(&settings, ID).is_err());
    }

    #[test]
    fn refuses_relative_and_parent_traversal_pointers() {
        assert!(parse_pointer("schema = 1\nroot = \"relative/path\"\n").is_err());
        assert!(parse_pointer("schema = 2\nroot = \"/abs/path\"\n").is_err());
        assert!(validate_external_target(Path::new("/tmp/a/../b")).is_err());
    }
}
