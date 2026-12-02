use super::test_helpers::*;
use super::*;
use tempfile::TempDir;

fn materialise_all(
    root: &Path,
    resolution: &[ResolvedDep],
) -> Result<Materialised, WorkspaceError> {
    materialise_resolution_with_spec_format(
        root,
        resolution,
        MaterialiseOptions {
            slot_integrity: SlotIntegrity::TrustPresence,
            spec_format: SpecFormat::Mixed,
            slot_verifier: None,
            lifecycle: SlotLifecycleMode::None,
            progress: vibe_core::progress::Progress::default(),
            rollback: None,
        },
    )
}

#[test]
fn deep_fresh_slot_is_refused_before_any_slot_is_written() {
    let root = TempDir::new().unwrap();
    let (short, _a) = dep_with_boot("short", "1.0.0", "", "boot/a.md", "# a");
    let deep_rel = format!("spec/{}/{}/leaf.md", "d".repeat(60), "e".repeat(60));
    let (deep, _b) = dep_with_boot("deep", "1.0.0", "", &deep_rel, "# deep");
    let limit = vibedeps::slot_abs_path(root.path(), &short.group, "short", &ver("1.0.0"))
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .count()
        + 40;
    path_budget::set_test_limit(Some(limit));
    let result = materialise_all(root.path(), &[short, deep]);
    assert!(
        matches!(&result, Err(WorkspaceError::PathTooLong { path, length, limit: l }) if *l == limit && *length > limit && path.ends_with("leaf.md")),
        "{result:?}"
    );
    let error = result.unwrap_err().to_string();
    assert!(error.starts_with("path too long: "));
    assert!(error.contains("move the project to a shorter root"));
    assert!(
        !root
            .path()
            .join(vibe_core::layout::current_vibedeps_root())
            .exists()
    );
}

#[test]
fn present_slot_is_not_measured() {
    let root = TempDir::new().unwrap();
    let deep_rel = format!("spec/{}/{}/leaf.md", "d".repeat(60), "e".repeat(60));
    let (deep, _b) = dep_with_boot("deep", "1.0.0", "", &deep_rel, "# deep");
    path_budget::set_test_limit(Some(usize::MAX));
    materialise_all(root.path(), std::slice::from_ref(&deep)).unwrap();
    path_budget::set_test_limit(Some(10));
    let second = materialise_all(root.path(), std::slice::from_ref(&deep)).unwrap();
    assert_eq!(second.skipped.len(), 1);
}
