specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#INIT-GROUP-PRECEDENCE");

use std::{fs, path::Path};

use vibe_core::manifest::{Manifest, change::ChangeContext};
use vibe_test_support::UserScratch;

fn assert_identity(root: &Path, group: &str, name: &str) {
    let manifest = Manifest::read(root.join("vibe.toml")).unwrap();
    let identity = manifest.project.as_ref().unwrap();
    assert_eq!(identity.name, name);
    assert_eq!(identity.group.as_ref().unwrap().as_str(), group);
    ChangeContext::for_node(&manifest, ".", None).unwrap();
}

fn init(user: &UserScratch, root: &Path, args: &[&str]) -> assert_cmd::assert::Assert {
    user.vibe()
        .args(["init", "--no-registry", "--author", "Tester"])
        .args(args)
        .arg("--path")
        .arg(root)
        .assert()
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-086#INIT-GROUP-FALLBACK")]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-086#INIT-MINUTE-ZERO")]
fn foundation_init_group_unnamed_roots() {
    let user = UserScratch::new();
    let dirs = tempfile::tempdir().unwrap();
    for (basename, group, name) in [
        ("My..TEAM", "local.my-team", "my-team"),
        ("42 Fleet", "local.p-42-fleet", "p-42-fleet"),
        ("___", "local.project", "project"),
        ("One--..Two", "local.one---two", "one-two"),
    ] {
        let root = dirs.path().join(basename);
        fs::create_dir(&root).unwrap();
        user.vibe()
            .current_dir(&root)
            .args(["init", ".", "--no-registry", "--author", "Tester"])
            .assert()
            .success();
        assert_identity(&root, group, name);
        for query in [
            &["units"][..],
            &["requirements"],
            &["change", "list"],
            &["check"],
        ] {
            user.vibe()
                .args(query)
                .arg("--path")
                .arg(&root)
                .assert()
                .success();
        }
    }
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-086#INIT-GROUP-PRECEDENCE")]
fn foundation_init_group_flags_and_settings() {
    let user = UserScratch::new();
    let dirs = tempfile::tempdir().unwrap();
    let root = dirs.path().join("42 Fleet");
    init(&user, &root, &["--name", "42 Fleet"]).failure();
    assert!(!root.exists());
    assert!(!user.settings.join("config.toml").exists());

    let config = user.settings.join("config.toml");
    fs::write(&config, "[init]\ndefault_group = 'org.wrong'").unwrap();
    init(&user, &root, &["--name", "demo"]).success();
    assert_identity(&root, "local.p-42-fleet", "demo");

    let settings = user.settings.join("settings.toml");
    fs::write(&settings, "[init]\ndefault_group = 'org.settings'").unwrap();
    let root = dirs.path().join("___");
    init(&user, &root, &[]).success();
    assert_identity(&root, "org.settings", "project");
    assert!(
        !fs::read_to_string(&config)
            .unwrap()
            .contains("org.settings")
    );

    let package = dirs.path().join("package-root");
    init(&user, &package, &["--type", "package"])
        .failure()
        .stderr(predicates::str::contains("requires `--group"));
    assert!(!package.exists());

    let root = dirs.path().join("My..TEAM");
    fs::write(settings, "[init]\ndefault_group = 'invalid'").unwrap();
    init(&user, &root, &[]).failure();
    assert!(!root.exists());
    init(
        &user,
        &root,
        &["--group", "org.explicit", "--name", "different"],
    )
    .success();
    assert_identity(&root, "org.explicit", "different");
}
