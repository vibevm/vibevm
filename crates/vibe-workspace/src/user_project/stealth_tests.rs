specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES");
use super::*;

fn manifest(root: &Path, anchor: &str) {
    std::fs::write(root.join("vibe.toml"), format!("[project]\nname='demo'\nversion='1.0.0'\nprocess_mode='openspec'\n[[project.sources]]\ndirectory='openspec'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='openspec'\nedition='2.2'\nmount='openspec'\nanchor='{anchor}'\n")).unwrap();
}

#[test]
fn render_stealth_redirect_isolated_and_overlay() {
    let root = tempfile::tempdir().unwrap();
    let a = tempfile::tempdir().unwrap();
    manifest(root.path(), "project");
    let isolated = render_stealth_redirect(root.path(), Some(a.path()));
    assert!(isolated.starts_with(HEADER));
    assert!(isolated.contains("OpenSpec + VibeVM Extensions"));
    assert!(isolated.contains("Isolated Stealth"));
    assert!(isolated.contains(&format!("{}/openspec/", root.path().display())));
    manifest(root.path(), "target");
    let overlay = render_stealth_redirect(root.path(), Some(a.path()));
    assert!(overlay.contains("Overlay Stealth"));
    assert!(overlay.contains(&format!("{}/openspec/", a.path().display())));
    assert!(overlay.contains("never touch another worktree"));
    assert!(
        render_stealth_redirect(root.path(), None)
            .contains("bound active source checkout is required")
    );
}

#[test]
fn cleanup_worktree_stealth_artifacts_preserves_sibling_owner() {
    let common = tempfile::tempdir().unwrap();
    let a = common.path().join("deleted-a");
    let b = common.path().join("deleted-b");
    let repo = Repository {
        common: common.path().to_owned(),
        top: None,
    };
    std::fs::create_dir(common.path().join("info")).unwrap();
    std::fs::write(
        common.path().join("info/exclude"),
        b"# unmanaged\nkeep-me\n",
    )
    .unwrap();
    exclude(&repo, &a, &["AGENTS.md"]).unwrap();
    exclude(&repo, &b, &["QWEN.md"]).unwrap();
    cleanup_worktree_stealth_artifacts(None, common.path(), &a).unwrap();
    let text = std::fs::read_to_string(common.path().join("info/exclude")).unwrap();
    assert!(!text.contains(&exclude_owner_key_from_canonical(&a)));
    assert!(text.contains(&exclude_owner_key_from_canonical(&b)));
    assert!(text.ends_with("# unmanaged\nkeep-me\n"));
    assert!(
        common
            .path()
            .join("info/.vibe-stealth-exclude.lock")
            .exists()
    );
    cleanup_worktree_stealth_artifacts(None, common.path(), &b).unwrap();
    assert_eq!(
        std::fs::read(common.path().join("info/exclude")).unwrap(),
        b"# unmanaged\nkeep-me\n"
    );
    assert_eq!(checkout_key_from_canonical(&a).len(), 16);
}

#[test]
fn cleanup_deleted_checkout_removes_only_its_mirrors_and_boot() {
    let common = tempfile::tempdir().unwrap();
    let settings = tempfile::tempdir().unwrap();
    let id = "a".repeat(32);
    let root = settings.path().join("project-overrides").join(&id);
    std::fs::create_dir_all(&root).unwrap();
    manifest(&root, "target");
    let repo = Repository {
        common: common.path().canonicalize().unwrap(),
        top: None,
    };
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
    let deleted = common.path().parent().unwrap().join("gone-checkout");
    let sibling = common.path().parent().unwrap().join("sibling-checkout");
    for path in [&deleted, &sibling] {
        let key = checkout_key_from_canonical(path);
        let mirror = root.join(format!(".vibe/mirrors/{key}"));
        std::fs::create_dir_all(mirror.join("openspec")).unwrap();
        std::fs::write(mirror.join("openspec/example.xml"), b"content").unwrap();
        std::fs::write(mirror.join(".mirror.lock"), b"").unwrap();
        let boot = root.join("vibevm/vibespecs/boot/local");
        std::fs::create_dir_all(&boot).unwrap();
        std::fs::write(boot.join(format!("STEALTH-BOOT-{key}.md")), b"boot").unwrap();
    }
    cleanup_worktree_stealth_artifacts(Some(settings.path()), &repo.common, &deleted).unwrap();
    let key = checkout_key_from_canonical(&deleted);
    assert!(!root.join(format!(".vibe/mirrors/{key}/openspec")).exists());
    assert!(
        root.join(format!(".vibe/mirrors/{key}/.mirror.lock"))
            .exists()
    );
    assert!(
        !root
            .join(format!("vibevm/vibespecs/boot/local/STEALTH-BOOT-{key}.md"))
            .exists()
    );
    let key = checkout_key_from_canonical(&sibling);
    assert!(
        root.join(format!(".vibe/mirrors/{key}/openspec/example.xml"))
            .exists()
    );
    assert!(
        root.join(format!("vibevm/vibespecs/boot/local/STEALTH-BOOT-{key}.md"))
            .exists()
    );
}

#[test]
fn materialize_preserves_protected_managed_file() {
    let root = tempfile::tempdir().unwrap();
    assert!(
        std::process::Command::new("git")
            .args(["init", "-q"])
            .arg(root.path())
            .status()
            .unwrap()
            .success()
    );
    let repo = Repository::discover(root.path()).unwrap();
    let external = tempfile::tempdir().unwrap();
    let old = format!("{HEADER}transferred dirty bytes\n");
    std::fs::write(root.path().join("AGENTS.md"), &old).unwrap();
    let report = materialize_protected(&repo, external.path(), false, &["AGENTS.md"]).unwrap();
    assert!(report.skipped_unmanaged.contains(&"AGENTS.md".into()));
    assert_eq!(
        std::fs::read_to_string(root.path().join("AGENTS.md")).unwrap(),
        old
    );
    assert!(has_managed_redirects(root.path()));
}
