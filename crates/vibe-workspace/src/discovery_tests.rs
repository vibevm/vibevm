specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES");
use super::*;

#[test]
fn discover_selected_with_stealth_preserves_malformed_manifest_error() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("vibe.toml"), "[broken").unwrap();
    assert!(matches!(
        Workspace::discover_selected_with_stealth(root.path(), None, None),
        Err(WorkspaceError::Manifest { .. })
    ));
    std::fs::write(
        root.path().join("vibe.toml"),
        "[project]\nname='demo'\nversion='1.0.0'\n",
    )
    .unwrap();
    let sub = root.path().join("sub");
    std::fs::create_dir(&sub).unwrap();
    assert!(matches!(
        Workspace::discover_selected_with_stealth(&sub, None, None),
        Err(WorkspaceError::SelectedPathNotNode { .. })
    ));
    let source = tempfile::tempdir().unwrap();
    let selected =
        Workspace::discover_selected_with_stealth(source.path(), Some(root.path()), None).unwrap();
    assert_eq!(
        selected.bound_target,
        Some(source.path().canonicalize().unwrap())
    );
    assert!(
        Workspace::discover_selected(root.path())
            .unwrap()
            .bound_target
            .is_none()
    );
}

#[cfg(unix)]
#[test]
fn stealth_discovery_does_not_follow_dangling_manifest() {
    let root = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink("absent", root.path().join("vibe.toml")).unwrap();
    assert!(matches!(
        Workspace::discover_selected_with_stealth(root.path(), None, None),
        Err(WorkspaceError::NoManifest { .. })
    ));
}

#[test]
fn stealth_bound_discovery_child() {
    let Some(target) = std::env::var_os("SDW_DISCOVERY_TARGET") else {
        return;
    };
    let result = Workspace::discover_selected_with_stealth(Path::new(&target), None, None);
    match std::env::var("SDW_DISCOVERY_EXPECT").unwrap().as_str() {
        "bound" => {
            let selected = result.unwrap();
            assert_eq!(
                selected.bound_target,
                Some(Path::new(&target).canonicalize().unwrap())
            );
            assert_ne!(selected.selected_root, selected.bound_target.unwrap());
        }
        "manifest" => assert!(matches!(result, Err(WorkspaceError::Manifest { .. }))),
        "entry" => assert!(matches!(result, Err(WorkspaceError::NoManifest { .. }))),
        "broken" => assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("bound stealth override is unavailable")
        ),
        _ => panic!("unknown discovery test case"),
    }
}

#[test]
fn stealth_binding_fallback_requires_an_absent_manifest_entry() {
    use crate::user_project::{bindings, stealth::Repository};
    let target = tempfile::tempdir().unwrap();
    let settings = tempfile::tempdir().unwrap();
    assert!(
        std::process::Command::new("git")
            .args(["init", "-q"])
            .arg(target.path())
            .status()
            .unwrap()
            .success()
    );
    let repo = Repository::discover(target.path()).unwrap();
    let id = "b".repeat(32);
    let root = settings.path().join("project-overrides").join(&id);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("vibe.toml"),
        "[project]\nname='stealth'\nversion='1.0.0'\n",
    )
    .unwrap();
    let mapping = bindings::OverrideBindings {
        schema: 1,
        bindings: vec![bindings::Mapping {
            stealth: Some(true),
            alias: "demo".into(),
            id,
            enabled: true,
            identities: vec![repo.identity().unwrap()],
        }],
        user_controls: vec![],
    };
    std::fs::write(
        settings.path().join(bindings::FILE),
        toml::to_string(&mapping).unwrap(),
    )
    .unwrap();
    let check = |expected| {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "discovery::discovery_tests::stealth_bound_discovery_child",
                "--nocapture",
            ])
            .env("VIBE_SETTINGS", settings.path())
            .env("SDW_DISCOVERY_TARGET", target.path())
            .env("SDW_DISCOVERY_EXPECT", expected)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(String::from_utf8_lossy(&out.stdout).contains("1 passed"));
    };
    check("bound");
    std::fs::write(target.path().join("vibe.toml"), "[broken").unwrap();
    check("manifest");
    std::fs::remove_file(target.path().join("vibe.toml")).unwrap();
    std::fs::create_dir(target.path().join("vibe.toml")).unwrap();
    check("entry");
    std::fs::remove_dir(target.path().join("vibe.toml")).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("missing", target.path().join("vibe.toml")).unwrap();
        check("entry");
        std::fs::remove_file(target.path().join("vibe.toml")).unwrap();
    }
    std::fs::remove_file(root.join("vibe.toml")).unwrap();
    check("broken");
}
