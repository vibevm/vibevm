//! Out-of-line unit oracles for the vibedeps cell.

use super::*;
use specmark::verifies;
use tempfile::TempDir;
use vibe_core::ContentHash;
use vibe_core::manifest::SpecFormat;

#[test]
fn auto_cas_uses_readonly_hardlinks_when_reflinks_are_unavailable() {
    use vibe_reflink::{CapabilityCache, LinkMode, volume_id};
    let tmp = tempfile::tempdir().unwrap();
    let entry = tmp.path().join("legacy-entry");
    // Legacy images weren't necessarily frozen on publication.
    write(&entry, "payload", "immutable");
    let mut cache = CapabilityCache::new();
    let volume = volume_id(tmp.path()).unwrap();
    cache.record(volume, volume, false);
    let slot = tmp.path().join("slot");
    for _ in 0..2 {
        let stats =
            cas::materialize_slot_from_cas(&entry, &slot, LinkMode::Auto, &mut cache).unwrap();
        assert_eq!((stats.hardlinked_files, stats.copied_files), (1, 0));
        assert!(
            slot.join("payload")
                .metadata()
                .unwrap()
                .permissions()
                .readonly()
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let a = entry.join("payload").metadata().unwrap();
            let b = slot.join("payload").metadata().unwrap();
            assert_eq!((a.dev(), a.ino()), (b.dev(), b.ino()));
        }
        fs::remove_dir_all(&slot).unwrap();
        assert!(
            entry
                .join("payload")
                .metadata()
                .unwrap()
                .permissions()
                .readonly()
        );
    }
    let stats = cas::materialize_slot_from_cas(&entry, &slot, LinkMode::Copy, &mut cache).unwrap();
    assert_eq!((stats.hardlinked_files, stats.copied_files), (0, 1));
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        assert_ne!(
            entry.join("payload").metadata().unwrap().ino(),
            slot.join("payload").metadata().unwrap().ino()
        );
    }
    assert!(
        !slot
            .join("payload")
            .metadata()
            .unwrap()
            .permissions()
            .readonly()
    );
}

#[cfg(target_os = "linux")]
#[test]
fn auto_cas_copies_between_volumes_without_linking() {
    use vibe_reflink::{CapabilityCache, LinkMode, same_volume};
    let source = tempfile::tempdir().unwrap();
    let Ok(other) = tempfile::tempdir_in("/dev/shm") else {
        return;
    };
    if same_volume(source.path(), other.path()).unwrap() {
        return;
    }
    let dest = other.path().join("slot");
    write(source.path(), "payload", "original");
    let stats = cas::materialize_slot_from_cas(
        source.path(),
        &dest,
        LinkMode::Auto,
        &mut CapabilityCache::new(),
    )
    .unwrap();
    assert_eq!(
        (
            stats.copied_files,
            stats.hardlinked_files,
            stats.symlinked_entries
        ),
        (1, 0, 0)
    );
    assert!(!dest.is_symlink());
    fs::write(dest.join("payload"), "updated").unwrap();
    assert_eq!(
        fs::read(source.path().join("payload")).unwrap(),
        b"original"
    );
}

const LEGACY_MANIFEST: &str =
    "[package]\ngroup='org.vibevm'\nname='wal'\nversion='1.0.0'\nkind='flow'\n";

#[cfg(test)]
fn version(s: &str) -> semver::Version {
    semver::Version::parse(s).unwrap()
}

#[cfg(test)]
fn g(s: &str) -> Group {
    Group::parse(s).unwrap()
}

#[cfg(test)]
fn source_hash() -> ContentHash {
    ContentHash::parse("sha256:1111111111111111111111111111111111111111111111111111111111111111")
        .unwrap()
}

#[cfg(test)]
fn write(dir: &Path, rel: impl AsRef<Path>, body: &str) {
    let path = dir.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

#[test]
fn slot_rel_path_is_group_name_version() {
    let rel = slot_rel_path(&g("org.vibevm"), "wal", &version("0.3.0"));
    assert_eq!(rel, crate::layout_paths::vibedeps("org.vibevm.wal/0.3.0"));
}

#[test]
fn slot_abs_path_joins_under_workspace_root() {
    let root = Path::new("ws-root");
    let abs = slot_abs_path(root, &g("org.vibevm"), "rust", &version("2.1.0"));
    assert!(abs.starts_with(root));
    assert!(abs.ends_with(crate::layout_paths::vibedeps_path("org.vibevm.rust/2.1.0")));
}

#[test]
fn materialise_copies_the_tree_verbatim() {
    let ws = TempDir::new().unwrap();
    let src = TempDir::new().unwrap();
    write(src.path(), "vibe.toml", LEGACY_MANIFEST);
    write(src.path(), "boot/10-flow-wal.md", "# boot");
    write(
        src.path(),
        crate::layout_paths::specs_path("flows/wal/WAL.md"),
        "# protocol",
    );

    let written = materialise(
        ws.path(),
        &g("org.vibevm"),
        "wal",
        &version("0.3.0"),
        src.path(),
        &source_hash(),
    )
    .unwrap();

    let slot = ws
        .path()
        .join(crate::layout_paths::vibedeps_path("org.vibevm.wal/0.3.0"));
    assert_eq!(
        fs::read_to_string(slot.join("vibe.toml")).unwrap(),
        LEGACY_MANIFEST
    );
    assert_eq!(
        fs::read_to_string(slot.join("boot/10-flow-wal.md")).unwrap(),
        "# boot"
    );
    assert_eq!(
        fs::read_to_string(slot.join(crate::layout_paths::specs_path("flows/wal/WAL.md"))).unwrap(),
        "# protocol"
    );
    // The returned footprint is slot-relative, forward-slashed, sorted —
    // so the expectation uses the forward-slashed string helper, not the
    // native-separator PathBuf one.
    assert_eq!(
        written,
        vec![
            PathBuf::from("boot/10-flow-wal.md"),
            PathBuf::from("vibe.toml"),
            PathBuf::from(crate::layout_paths::specs("flows/wal/WAL.md")),
        ]
    );
}

/// A materialised copy's managed boot block is neutralised, and nothing
/// else about the copy changes.
///
/// A harness that discovers context files downward concatenates this file
/// into a session rooted above the dependency root, and the package's own
/// router would then be a second project's boot rules in this project's
/// context (PROP-076 `#SYS-NO-RECURSION`). The prose scope sentence is a
/// sentence a model may skip; this is the mechanical half.
#[test]
fn materialise_neutralises_a_copied_managed_boot_block() {
    let ws = TempDir::new().unwrap();
    let src = TempDir::new().unwrap();
    write(src.path(), "vibe.toml", LEGACY_MANIFEST);
    let authored = "# The package's own rules\n\nkeep me\n";
    let carried = format!("{authored}\n<vibevm>\nPACKAGE ROUTER\n</vibevm>\n");
    for name in crate::boot_artifacts::REDIRECT_FILES {
        write(src.path(), name, &carried);
    }
    write(src.path(), "docs/README.md", &carried);

    materialise(
        ws.path(),
        &g("org.vibevm"),
        "wal",
        &version("0.3.0"),
        src.path(),
        &source_hash(),
    )
    .unwrap();
    let slot = ws
        .path()
        .join(crate::layout_paths::vibedeps_path("org.vibevm.wal/0.3.0"));

    for name in crate::boot_artifacts::REDIRECT_FILES {
        let copied = fs::read_to_string(slot.join(name)).unwrap();
        assert!(
            copied.starts_with(authored),
            "{name}: every byte outside the block is the package's own:\n{copied}"
        );
        assert!(
            copied.contains(crate::boot_artifacts::NEUTRALISED_BODY),
            "{name}: the block says it does not apply:\n{copied}"
        );
        assert!(!copied.contains("PACKAGE ROUTER"), "{name}");
    }
    // A file of another name is not an instruction file, whatever it holds.
    assert_eq!(
        fs::read_to_string(slot.join("docs/README.md")).unwrap(),
        carried
    );

    // The slot record witnesses the bytes actually placed, so verification
    // of the copy agrees with what is on disk.
    let record = read_slot_record(&slot).unwrap();
    for name in crate::boot_artifacts::REDIRECT_FILES {
        let row = record
            .files
            .iter()
            .find(|file| file.path == *name)
            .unwrap_or_else(|| panic!("{name} is recorded"));
        assert_eq!(row.sha256, sha256_file(&slot.join(name)).unwrap());
    }

    // Re-materialising the same source writes nothing: the neutralised
    // bytes are a pure function of the copied ones.
    let report = materialise_with_report(
        ws.path(),
        &g("org.vibevm"),
        "wal",
        &version("0.3.0"),
        src.path(),
        CopyMode::Copy,
        &source_hash(),
    )
    .unwrap();
    assert!(
        report.written.is_empty(),
        "an unchanged copy is not rewritten: {:?}",
        report.written
    );
}

#[test]
fn materialise_skips_dot_git() {
    let ws = TempDir::new().unwrap();
    let src = TempDir::new().unwrap();
    write(src.path(), "vibe.toml", LEGACY_MANIFEST);
    write(src.path(), ".git/config", "[core]");
    write(src.path(), ".git/objects/ab/cdef", "blob");
    // A `.git` nested deeper than the root is skipped too.
    write(src.path(), "boot/.git/HEAD", "ref: refs/heads/main");
    write(src.path(), "boot/snippet.md", "# snippet");

    let written = materialise(
        ws.path(),
        &g("org.vibevm"),
        "w",
        &version("1.0.0"),
        src.path(),
        &source_hash(),
    )
    .unwrap();

    let slot = ws
        .path()
        .join(crate::layout_paths::vibedeps_path("org.vibevm.w/1.0.0"));
    assert!(slot.join("vibe.toml").is_file());
    assert!(slot.join("boot/snippet.md").is_file());
    assert!(!slot.join(".git").exists());
    assert!(!slot.join("boot/.git").exists());
    assert_eq!(
        written,
        vec![PathBuf::from("boot/snippet.md"), PathBuf::from("vibe.toml")]
    );
}

#[test]
fn materialise_is_idempotent_and_removes_recorded_stale_files() {
    let ws = TempDir::new().unwrap();
    let src1 = TempDir::new().unwrap();
    write(src1.path(), "vibe.toml", LEGACY_MANIFEST);
    write(src1.path(), "stale.md", "remove me");
    materialise(
        ws.path(),
        &g("org.vibevm"),
        "auth",
        &version("0.1.0"),
        src1.path(),
        &source_hash(),
    )
    .unwrap();

    // Re-materialise from a source that no longer carries `stale.md`.
    let src2 = TempDir::new().unwrap();
    let replacement_manifest = LEGACY_MANIFEST.replace("1.0.0", "2.0.0");
    write(src2.path(), "vibe.toml", &replacement_manifest);
    let written = materialise(
        ws.path(),
        &g("org.vibevm"),
        "auth",
        &version("0.1.0"),
        src2.path(),
        &source_hash(),
    )
    .unwrap();

    let slot = ws
        .path()
        .join(crate::layout_paths::vibedeps_path("org.vibevm.auth/0.1.0"));
    assert_eq!(
        fs::read_to_string(slot.join("vibe.toml")).unwrap(),
        replacement_manifest
    );
    assert!(
        !slot.join("stale.md").exists(),
        "stale file must be cleared"
    );
    assert_eq!(written, vec![PathBuf::from("vibe.toml")]);
}

#[test]
fn materialise_errors_when_source_missing() {
    let ws = TempDir::new().unwrap();
    let missing = ws.path().join("no-such-source");
    let err = materialise(
        ws.path(),
        &g("org.vibevm"),
        "ghost",
        &version("0.1.0"),
        &missing,
        &source_hash(),
    )
    .unwrap_err();
    assert!(matches!(err, WorkspaceError::Io { .. }), "{err}");
}

#[test]
fn is_materialised_reflects_slot_presence() {
    let ws = TempDir::new().unwrap();
    let src = TempDir::new().unwrap();
    write(src.path(), "vibe.toml", LEGACY_MANIFEST);
    assert!(!is_materialised(
        ws.path(),
        &g("org.vibevm"),
        "fmt",
        &version("1.0.0")
    ));
    materialise(
        ws.path(),
        &g("org.vibevm"),
        "fmt",
        &version("1.0.0"),
        src.path(),
        &source_hash(),
    )
    .unwrap();
    assert!(is_materialised(
        ws.path(),
        &g("org.vibevm"),
        "fmt",
        &version("1.0.0")
    ));
}

#[test]
fn remove_slot_deletes_and_reports() {
    let ws = TempDir::new().unwrap();
    let src = TempDir::new().unwrap();
    write(src.path(), "vibe.toml", LEGACY_MANIFEST);
    materialise(
        ws.path(),
        &g("org.vibevm"),
        "wal",
        &version("0.3.0"),
        src.path(),
        &source_hash(),
    )
    .unwrap();

    assert!(remove_slot(ws.path(), &g("org.vibevm"), "wal", &version("0.3.0")).unwrap());
    assert!(!is_materialised(
        ws.path(),
        &g("org.vibevm"),
        "wal",
        &version("0.3.0")
    ));
    // A second removal finds nothing to do.
    assert!(!remove_slot(ws.path(), &g("org.vibevm"), "wal", &version("0.3.0")).unwrap());
}

#[test]
#[verifies(
    "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-022#hardlink",
    r = 1
)]
fn materialise_hardlink_mode_places_the_full_tree() {
    let ws = TempDir::new().unwrap();
    let src = TempDir::new().unwrap();
    write(src.path(), "vibe.toml", LEGACY_MANIFEST);
    write(src.path(), "boot/s.md", "# s");
    let written = materialise_with(
        ws.path(),
        &g("org.vibevm"),
        "w",
        &version("1.0.0"),
        src.path(),
        CopyMode::Hardlink,
        &source_hash(),
    )
    .unwrap();
    let slot = ws
        .path()
        .join(crate::layout_paths::vibedeps_path("org.vibevm.w/1.0.0"));
    // Hardlinked (or copy-fallback) — either way the content is present
    // and the footprint matches a copy materialisation.
    assert_eq!(
        fs::read_to_string(slot.join("vibe.toml")).unwrap(),
        LEGACY_MANIFEST
    );
    assert!(slot.join("boot/s.md").is_file());
    assert_eq!(
        written,
        vec![PathBuf::from("boot/s.md"), PathBuf::from("vibe.toml")]
    );
}

#[test]
#[verifies(
    "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-022#in-place",
    r = 1
)]
fn in_place_slot_path_is_unversioned() {
    let rel = in_place_slot_rel_path(&g("org.vibevm"), "chromium");
    assert_eq!(rel, crate::layout_paths::vibedeps("org.vibevm.chromium"));
    let abs = in_place_slot_abs_path(Path::new("ws"), &g("org.vibevm"), "chromium");
    assert!(abs.ends_with(crate::layout_paths::vibedeps_path("org.vibevm.chromium")));
}

#[test]
#[verifies(
    "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-022#in-place",
    r = 1
)]
fn materialise_in_place_moves_the_clone_keeping_git() {
    let ws = TempDir::new().unwrap();
    let clone = TempDir::new().unwrap();
    write(clone.path(), "vibe.toml", LEGACY_MANIFEST);
    write(clone.path(), ".git/HEAD", "ref: refs/heads/main\n");
    write(clone.path(), "src/main.rs", "fn main() {}");

    materialise_in_place(ws.path(), &g("org.vibevm"), "giant", clone.path()).unwrap();

    let slot = ws
        .path()
        .join(crate::layout_paths::vibedeps_path("org.vibevm.giant"));
    assert!(slot.join("vibe.toml").is_file());
    assert!(slot.join("src/main.rs").is_file());
    assert!(slot.join(".git/HEAD").is_file());
    assert!(is_in_place_slot(ws.path(), &g("org.vibevm"), "giant"));
    assert!(!clone.path().join("vibe.toml").exists());
}

#[test]
#[verifies(
    "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-022#in-place",
    r = 1
)]
fn is_in_place_slot_false_for_a_versioned_copy() {
    let ws = TempDir::new().unwrap();
    // A versioned `copy` slot has no `.git` at the <group>.<name> level,
    // so it is not mistaken for an in-place slot.
    let src = TempDir::new().unwrap();
    write(src.path(), "vibe.toml", LEGACY_MANIFEST);
    materialise(
        ws.path(),
        &g("org.vibevm"),
        "wal",
        &version("0.3.0"),
        src.path(),
        &source_hash(),
    )
    .unwrap();
    assert!(!is_in_place_slot(ws.path(), &g("org.vibevm"), "wal"));
}

#[test]
fn remove_in_place_slot_deletes_and_reports() {
    let ws = TempDir::new().unwrap();
    let clone = TempDir::new().unwrap();
    write(clone.path(), ".git/HEAD", "ref: refs/heads/main\n");
    write(clone.path(), "f", "x");
    materialise_in_place(ws.path(), &g("org.vibevm"), "big", clone.path()).unwrap();
    assert!(remove_in_place_slot(ws.path(), &g("org.vibevm"), "big").unwrap());
    assert!(!is_in_place_slot(ws.path(), &g("org.vibevm"), "big"));
    // A second removal finds nothing to do.
    assert!(!remove_in_place_slot(ws.path(), &g("org.vibevm"), "big").unwrap());
}

#[test]
#[verifies(
    "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-022#vendoring",
    r = 1
)]
fn ensure_gitignored_appends_once() {
    let ws = TempDir::new().unwrap();
    let entry = crate::layout_paths::vibedeps("org.vibevm.giant");
    ensure_gitignored(ws.path(), &entry).unwrap();
    let gi = fs::read_to_string(ws.path().join(".gitignore")).unwrap();
    assert!(gi.contains(&format!("{entry}/")), "{gi}");
    // Idempotent — a second call does not duplicate the entry.
    ensure_gitignored(ws.path(), &entry).unwrap();
    let gi2 = fs::read_to_string(ws.path().join(".gitignore")).unwrap();
    assert_eq!(gi2.matches(&entry).count(), 1, "{gi2}");
}

#[test]
fn mixed_format_keeps_payload_verbatim_and_writes_the_slot_record() {
    let ws = TempDir::new().unwrap();
    let src = TempDir::new().unwrap();
    write(src.path(), "README.md", "# Package\n");
    write(
        src.path(),
        crate::layout_paths::specs_path("guide.md"),
        "# Guide\n",
    );

    materialise_with_spec_format(
        ws.path(),
        &g("org.vibevm"),
        "mixed",
        &version("1.0.0"),
        src.path(),
        CopyMode::Copy,
        SpecFormat::Mixed,
        &source_hash(),
    )
    .unwrap();

    let slot = slot_abs_path(ws.path(), &g("org.vibevm"), "mixed", &version("1.0.0"));
    assert_eq!(fs::read(slot.join("README.md")).unwrap(), b"# Package\n");
    assert_eq!(
        fs::read(slot.join(crate::layout_paths::specs_path("guide.md"))).unwrap(),
        b"# Guide\n"
    );
    assert!(!slot.join(DERIVED_MANIFEST_FILENAME).exists());
    assert!(slot.join(SLOT_RECORD_FILENAME).is_file());
    assert!(format_is_current(&slot, SpecFormat::Mixed));
}
