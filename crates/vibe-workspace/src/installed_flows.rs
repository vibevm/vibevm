specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-FILE");

use anyhow::{Context, Result, ensure};
use vibe_core::PackageKind;
use vibe_core::manifest::{LockedPackage, Lockfile, Manifest, Materialization};
use vibe_safefs::{Pinned, Project};

use crate::vibedeps::{in_place_slot_rel_path, slot_rel_path};

/// A lock-selected flow and the directory that holds its declared process files.
pub struct InstalledFlow {
    /// Locked `group/name` identity.
    pub coordinate: String,
    /// Held slot directory, used for subsequent package-relative reads.
    pub root: Pinned,
    /// Manifest parsed from this slot and checked against the lock.
    pub manifest: Manifest,
}

/// Read installed flow manifests in lock order from the held absolute workspace root.
/// A missing lock means there are no installed flows; an invalid lock or slot is an error.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-RESOLUTION")]
pub fn installed_flows(workspace: &Project) -> Result<Vec<InstalledFlow>> {
    let Some(bytes) = workspace.read_source_bytes(Lockfile::FILENAME)? else {
        return Ok(Vec::new());
    };
    let lock = Lockfile::parse_str(std::str::from_utf8(&bytes).context("vibe.lock is not UTF-8")?)?;
    lock.packages
        .iter()
        .filter(|p| p.kind == PackageKind::Flow)
        .map(|p| read_flow(workspace, p))
        .collect()
}

fn read_flow(workspace: &Project, locked: &LockedPackage) -> Result<InstalledFlow> {
    let coordinate = format!("{}/{}", locked.group, locked.name);
    let relative = match locked.materialization {
        Materialization::Copy | Materialization::Hardlink => {
            slot_rel_path(&locked.group, &locked.name, &locked.version)
        }
        Materialization::InPlace => in_place_slot_rel_path(&locked.group, &locked.name),
    };
    let root = workspace.dir(&relative.split('/').collect::<Vec<_>>(), false)?;
    let bytes = workspace
        .read_source_bytes_in(&root, Manifest::FILENAME)?
        .with_context(|| format!("missing installed flow manifest: {coordinate}"))?;
    let manifest = Manifest::parse_str(
        std::str::from_utf8(&bytes)
            .with_context(|| format!("installed flow manifest is not UTF-8: {coordinate}"))?,
    )?;
    ensure!(
        manifest
            .package
            .as_ref()
            .is_some_and(|p| p.kind == locked.kind
                && p.group == locked.group
                && p.name == locked.name
                && p.version == locked.version),
        "installed flow identity mismatch: {coordinate}"
    );
    Ok(InstalledFlow {
        coordinate,
        root,
        manifest,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::Path};
    use vibe_core::{ContentHash, Group, PackageName};

    const STARTER: &str = r#"[package]
group="org.demo"
name="starter"
version="1.0.0"
kind="flow"
[[process]]
name="desk"
path="desk.toml"
"#;

    fn locked(name: &str, kind: PackageKind) -> LockedPackage {
        LockedPackage {
            kind,
            name: PackageName::parse(name).unwrap(),
            group: Group::parse("org.demo").unwrap(),
            version: semver::Version::new(1, 0, 0),
            bridge: false,
            authors: Vec::new(),
            registry: None,
            source_url: "file:///fixture".into(),
            source_ref: None,
            resolved_commit: None,
            content_hash: ContentHash::parse("sha256:aa").unwrap(),
            embedded_sources: Vec::new(),
            boot_snippet: None,
            files_written: Vec::new(),
            dependencies: Vec::new(),
            required_by: Vec::new(),
            admitted_by: None,
            via_override: None,
            overridden: false,
            source_kind: None,
            via_redirect: None,
            features: Vec::new(),
            subskills_active: Vec::new(),
            describes: None,
            language: None,
            materialization: Materialization::Copy,
            template: None,
            via_channel: None,
        }
    }

    fn write_lock(root: &Path, packages: Vec<LockedPackage>) {
        let mut lock = Lockfile::empty("fixture", "1970-01-01T00:00:00Z");
        lock.packages = packages;
        lock.write(root.join(Lockfile::FILENAME)).unwrap();
    }

    fn write_slot(slot: &Path, body: &str) {
        fs::create_dir_all(slot).unwrap();
        fs::write(slot.join(Manifest::FILENAME), body).unwrap();
    }

    fn versioned_slot(root: &Path, p: &LockedPackage) -> std::path::PathBuf {
        root.join(slot_rel_path(&p.group, &p.name, &p.version))
    }

    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-RESOLUTION")]
    fn installed_flow_reader_ignores_stray_slots() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let workspace = Project::open(dir).unwrap();
        let starter = locked("starter", PackageKind::Flow);
        write_slot(&versioned_slot(dir, &starter), STARTER);
        let mut another = locked("another", PackageKind::Flow);
        another.materialization = Materialization::Hardlink;
        write_slot(
            &versioned_slot(dir, &another),
            &STARTER.replace("starter", "another"),
        );
        assert!(installed_flows(&workspace).unwrap().is_empty());
        write_lock(
            dir,
            vec![locked("tool", PackageKind::Tool), starter.clone()],
        );
        let flows = installed_flows(&workspace).unwrap();
        assert_eq!(flows.len(), 1);
        assert_eq!(flows[0].coordinate, "org.demo/starter");

        // The two packages both declare desk. Registration preserves lock order;
        // ambiguity is a property of selection, not of this list.
        write_lock(dir, vec![starter, another]);
        let flows = installed_flows(&workspace).unwrap();
        assert_eq!(
            flows
                .iter()
                .map(|f| f.coordinate.as_str())
                .collect::<Vec<_>>(),
            ["org.demo/starter", "org.demo/another"]
        );
    }

    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-RESOLUTION")]
    fn installed_flow_reader_ignores_stray_slots_rejects_duplicate_before_lookup() {
        let tmp = tempfile::tempdir().unwrap();
        let workspace = Project::open(tmp.path()).unwrap();
        write_lock(
            tmp.path(),
            vec![
                locked("starter", PackageKind::Flow),
                locked("starter", PackageKind::Tool),
            ],
        );
        let error = installed_flows(&workspace).err().unwrap();
        assert!(
            matches!(error.downcast_ref::<vibe_core::Error>(), Some(vibe_core::Error::InvalidLockfile { reason }) if reason == "duplicate lock package: org.demo/starter")
        );
    }

    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-FILE")]
    fn installed_flow_reader_ignores_stray_slots_in_place() {
        let tmp = tempfile::tempdir().unwrap();
        let workspace = Project::open(tmp.path()).unwrap();
        let mut starter = locked("starter", PackageKind::Flow);
        starter.materialization = Materialization::InPlace;
        let slot = tmp
            .path()
            .join(in_place_slot_rel_path(&starter.group, &starter.name));
        write_lock(tmp.path(), vec![starter]);
        write_slot(&slot, STARTER);
        let flows = installed_flows(&workspace).unwrap();
        assert_eq!(flows.len(), 1);
        assert_eq!(
            workspace
                .read_source_bytes_in(&flows[0].root, Manifest::FILENAME)
                .unwrap()
                .unwrap(),
            STARTER.as_bytes()
        );
        write_slot(&slot, &STARTER.replace("1.0.0", "1.1.0"));
        assert_eq!(
            installed_flows(&workspace).err().unwrap().to_string(),
            "installed flow identity mismatch: org.demo/starter"
        );
    }

    #[cfg(unix)]
    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-FILE")]
    fn installed_flow_reader_ignores_stray_slots_refuses_linked_ancestor() {
        let tmp = tempfile::tempdir().unwrap();
        let workspace = Project::open(tmp.path()).unwrap();
        let starter = locked("starter", PackageKind::Flow);
        let slot = versioned_slot(tmp.path(), &starter);
        write_slot(&slot, STARTER);
        write_lock(tmp.path(), vec![starter]);
        let parent = slot.parent().unwrap();
        let moved = tmp.path().join("moved");
        fs::rename(parent, &moved).unwrap();
        std::os::unix::fs::symlink(moved, parent).unwrap();
        assert!(installed_flows(&workspace).is_err());
    }
}
