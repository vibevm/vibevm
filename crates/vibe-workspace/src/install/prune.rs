//! Stale-slot pruning: the dependency tree holds exactly the current
//! resolution and no empty husks.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW");

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;

use crate::{WorkspaceError, layout_paths, vibedeps};

use super::InstallRollback;
use super::io_err;

/// Remove every dependency slot whose path is not in `kept`, returning
/// the removed slot paths (sorted). A `<kind>-<name>` directory left with
/// no surviving version is removed too, so the dependency tree holds exactly the
/// current resolution and no empty husks.
///
/// Symlink safety (`VWT-04`):
/// - When the entire `vibevm/vibedeps` root is a symlink/junction (shared
///   across worktrees), pruning is a safe no-op returning an empty list so
///   sibling worktrees' slots are never removed.
/// - When an individual version slot (`vibevm/vibedeps/<pkg>/<ver>`) is a
///   symlink/junction pointing into a shared CAS store, ONLY the symlink or
///   junction itself is unlinked — never recursing into or deleting the CAS
///   target.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW"
)]
pub(super) fn prune_stale_slots(
    workspace_root: &Path,
    kept: &[String],
    rollback: &mut InstallRollback,
) -> Result<Vec<String>, WorkspaceError> {
    let vibedeps_dir = workspace_root.join(vibe_core::layout::current_vibedeps_root());
    let root_meta = match fs::symlink_metadata(&vibedeps_dir) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(io_err(&vibedeps_dir, err)),
    };
    // Whole-root symlinked `vibedeps` is shared across worktrees: safe no-op.
    if vibe_reflink::is_symlink_or_junction(&root_meta) || !root_meta.is_dir() {
        return Ok(Vec::new());
    }

    let keep: HashSet<&str> = kept.iter().map(String::as_str).collect();
    let mut pruned = Vec::new();
    for kind_name in fs::read_dir(&vibedeps_dir).map_err(|e| io_err(&vibedeps_dir, e))? {
        let kind_name = kind_name.map_err(|e| io_err(&vibedeps_dir, e))?;
        let kind_name_dir = kind_name.path();
        let kind_ft =
            fs::symlink_metadata(&kind_name_dir).map_err(|e| io_err(&kind_name_dir, e))?;
        if vibe_reflink::is_symlink_or_junction(&kind_ft) || !kind_ft.is_dir() {
            continue;
        }
        // An in-place slot is the `<kind>-<name>` dir itself — a git working
        // tree (PROP-022 §2.4), not a container of versioned slots. Skip it:
        // its lifecycle is the move-into-slot / destructive-guard path, never
        // version pruning.
        if kind_name_dir.join(".git").exists() {
            continue;
        }
        let kn = kind_name.file_name().to_string_lossy().into_owned();
        let mut any_kept = false;
        for version in fs::read_dir(&kind_name_dir).map_err(|e| io_err(&kind_name_dir, e))? {
            let version = version.map_err(|e| io_err(&kind_name_dir, e))?;
            let version_dir = version.path();
            let version_meta =
                fs::symlink_metadata(&version_dir).map_err(|e| io_err(&version_dir, e))?;
            let is_symlink = vibe_reflink::is_symlink_or_junction(&version_meta);
            if !is_symlink && !version_meta.is_dir() {
                continue;
            }
            let ver = version.file_name().to_string_lossy().into_owned();
            let rel = layout_paths::vibedeps(format!("{kn}/{ver}"));
            if keep.contains(rel.as_str()) {
                any_kept = true;
            } else {
                if is_symlink {
                    // Per-slot symlink/junction: unlink ONLY the link, never
                    // recursing into or deleting the shared CAS target.
                    vibedeps::cas::unlink_symlink_or_junction(&version_dir)
                        .map_err(|e| io_err(&version_dir, e))?;
                } else {
                    rollback.remove(&version_dir)?;
                }
                pruned.push(rel);
            }
        }
        if !any_kept {
            let _ = fs::remove_dir(&kind_name_dir);
        }
    }
    pruned.sort();
    Ok(pruned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    #[specmark::spec(
        verifies = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW"
    )]
    fn prune_unlinks_stale_per_slot_symlink_without_touching_cas_target() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().join("ws");
        let cas_stale = tmp.path().join("cas/org.demo.pkg/1.0.0/aaaa");
        let cas_kept = tmp.path().join("cas/org.demo.pkg/2.0.0/bbbb");
        fs::create_dir_all(&cas_stale).unwrap();
        fs::create_dir_all(&cas_kept).unwrap();
        fs::write(cas_stale.join("payload.txt"), b"stale-cas-bytes").unwrap();
        fs::write(cas_kept.join("payload.txt"), b"kept-cas-bytes").unwrap();

        let pkg_dir = ws
            .join(vibe_core::layout::current_vibedeps_root())
            .join("org.demo.pkg");
        fs::create_dir_all(&pkg_dir).unwrap();
        std::os::unix::fs::symlink(&cas_stale, pkg_dir.join("1.0.0")).unwrap();
        std::os::unix::fs::symlink(&cas_kept, pkg_dir.join("2.0.0")).unwrap();

        let kept = vec![layout_paths::vibedeps("org.demo.pkg/2.0.0")];
        let mut rollback = InstallRollback::new(&ws);
        let pruned = prune_stale_slots(&ws, &kept, &mut rollback).unwrap();

        assert_eq!(pruned, vec![layout_paths::vibedeps("org.demo.pkg/1.0.0")]);
        assert!(fs::symlink_metadata(pkg_dir.join("1.0.0")).is_err());
        assert!(fs::symlink_metadata(pkg_dir.join("2.0.0")).is_ok());
        // Shared CAS target MUST remain completely untouched.
        assert_eq!(
            fs::read(cas_stale.join("payload.txt")).unwrap(),
            b"stale-cas-bytes"
        );
        assert_eq!(
            fs::read(cas_kept.join("payload.txt")).unwrap(),
            b"kept-cas-bytes"
        );
    }

    #[cfg(unix)]
    #[test]
    #[specmark::spec(
        verifies = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW"
    )]
    fn prune_is_safe_noop_when_whole_vibedeps_root_is_symlinked() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = tmp.path().join("ws");
        let shared = tmp.path().join("shared-vibedeps");
        let sibling_slot = shared.join("org.sibling.pkg/1.0.0");
        fs::create_dir_all(&sibling_slot).unwrap();
        fs::write(sibling_slot.join("keep.txt"), b"sibling-worktree-data").unwrap();

        let deps_root = ws.join(vibe_core::layout::current_vibedeps_root());
        fs::create_dir_all(deps_root.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&shared, &deps_root).unwrap();

        let mut rollback = InstallRollback::new(&ws);
        let pruned = prune_stale_slots(&ws, &[], &mut rollback).unwrap();

        assert!(pruned.is_empty(), "whole-root symlink must be a safe no-op");
        assert!(
            fs::symlink_metadata(&deps_root)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            fs::read(sibling_slot.join("keep.txt")).unwrap(),
            b"sibling-worktree-data"
        );
    }

    #[cfg(unix)]
    #[test]
    #[specmark::spec(
        verifies = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW"
    )]
    fn symlink_cas_slot_reads_under_trusted_policy_and_refuses_inner_or_untrusted() {
        use crate::vibedeps::cas::{cas_key, ensure_cas_entry, materialize_slot_from_cas};
        use crate::vibedeps::{
            SlotFile, SlotRecord, prepare_declared_query_read_with_policy as read_q, sha256_bytes,
            slot_rel_path, write_slot_record,
        };
        use vibe_core::{ContentHash, Group, PackageKind, manifest::SpecFormat};
        use vibe_reflink::{CapabilityCache, LinkMode};
        use vibe_safefs::{Project, TrustedVibedepsPolicy};
        use vibe_spec::InstalledSourceExpectation;

        const MANIFEST: &str = "[package]\nname = \"demo\"\ngroup = \"org.example\"\nkind = \"flow\"\nversion = \"1.0.0\"\n\n[[package.sources]]\nfile = \"vibevm/vibespecs/guide.md\"\nmedia = \"text/markdown\"\ninterpretation = \"vibe-spec\"\nrole = \"spec\"\nloading = \"scan\"\n";
        const GUIDE: &[u8] = b"# Guide\nhello\n";

        let tmp = tempfile::tempdir().unwrap();
        let (store, ws) = (tmp.path().join("lib/store/vibedeps"), tmp.path().join("ws"));
        fs::create_dir_all(&ws).unwrap();
        let hash = ContentHash::parse(&format!("sha256:{}", "a".repeat(64))).unwrap();
        let sf = |p: &str, b: &[u8]| SlotFile {
            path: p.into(),
            sha256: sha256_bytes(b),
            source: None,
            disposition: None,
        };
        let entry = ensure_cas_entry(
            &store,
            "org.example.demo",
            "1.0.0",
            &cas_key(hash.as_str(), "mixed", "", ""),
            |stage| {
                fs::create_dir_all(stage.join("vibevm/vibespecs"))?;
                fs::write(stage.join("vibe.toml"), MANIFEST)?;
                fs::write(stage.join("vibevm/vibespecs/guide.md"), GUIDE)?;
                let record = SlotRecord {
                    schema: 1,
                    source_hash: hash.clone(),
                    spec_format: SpecFormat::Mixed,
                    converter_recipe: None,
                    derived_hash: None,
                    overlay_hash: None,
                    files: vec![
                        sf("vibe.toml", MANIFEST.as_bytes()),
                        sf("vibevm/vibespecs/guide.md", GUIDE),
                    ],
                };
                write_slot_record(stage, &record).map_err(io::Error::other)
            },
        )
        .unwrap();

        let group = Group::parse("org.example").unwrap();
        let slot_rel = slot_rel_path(&group, "demo", &"1.0.0".parse().unwrap());
        let mut cache = CapabilityCache::new();
        assert_eq!(
            materialize_slot_from_cas(
                &entry.path,
                &ws.join(&slot_rel),
                LinkMode::Symlink,
                &mut cache,
            )
            .unwrap()
            .symlinked_entries,
            1
        );

        let project = Project::open(&ws).unwrap();
        let exp = InstalledSourceExpectation {
            kind: PackageKind::Flow,
            group,
            name: "demo".into(),
            version: "1.0.0".into(),
            source_hash: hash,
            materialized_format: SpecFormat::Mixed,
        };
        let wrong = TrustedVibedepsPolicy::with_trusted_roots(vec![tmp.path().join("other")]);
        let trusted = TrustedVibedepsPolicy::with_trusted_roots(vec![store]);
        assert!(read_q(&project, &slot_rel, &exp, &TrustedVibedepsPolicy::strict()).is_err());
        assert!(read_q(&project, &slot_rel, &exp, &wrong).is_err());
        assert!(
            read_q(&project, &slot_rel, &exp, &trusted)
                .unwrap()
                .is_some()
        );

        // Inner symlink inside the CAS slot MUST still be hard-refused.
        let secret = tmp.path().join("secret.md");
        fs::write(&secret, GUIDE).unwrap();
        fs::remove_file(entry.path.join("vibevm/vibespecs/guide.md")).unwrap();
        std::os::unix::fs::symlink(&secret, entry.path.join("vibevm/vibespecs/guide.md")).unwrap();
        assert!(read_q(&project, &slot_rel, &exp, &trusted).is_err());
    }
}
