//! The same placement is checked anew for each publication.
use specmark::spec;
use std::{fs, path::Path, process::Command};
use vibe_safefs::Project;
use vibe_workflow::{
    error::WorkflowErrorCode::{SecretDetected, UnsafePath},
    model::StorageKind::{Custom, Private, Shared},
    portable::{Bundle, preflight},
};

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE");

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
fn put(root: &Path, path: &str, bytes: &[u8]) {
    let p = root.join(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, bytes).unwrap();
}
#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-PORTABLE-STATE")]
fn publishability_checks_every_write() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().join("consumer");
    fs::create_dir(&root).unwrap();
    let outside = home.path().join("outside");
    put(&outside, "result.txt", b"sentinel");
    git(&root, &["init", "-q"]);
    let ignore=b".vibe/\nvibevm/workflows/ignored/\nvibevm/workflows/mixed/\nvibevm/workflows/with-child/evidence/\n/custom*/\n";
    put(&root, ".gitignore", ignore);
    put(&root, "elsewhere/book.txt", b"book");
    let indexed = [
        "elsewhere/book.txt",
        ".vibe/workflows/forced/book.txt",
        "vibevm/workflows/mixed/workflow.toml",
        "vibevm/workflows/with-child/workflow.toml",
        "customA/receipt.json",
    ];
    for path in indexed {
        put(&root, path, b"tracked");
        git(&root, &["add", "-f", "--", path]);
    }
    put(&root, "src/check.rs", b"src/check.rs");
    put(
        &root,
        "specmap.toml",
        b"namespace='consumer'\nspec_roots=['custom-specs']\n",
    );
    let index = fs::read(root.join(".git/index")).unwrap();
    let project = Project::open(&root).unwrap();
    let parent = project.root_dir().unwrap();
    let check = |p, k, g, b| preflight(&project, &parent, p, k, g, b);
    let clean = Bundle::from([
        ("workflow.toml".into(), b"revision = 1".to_vec()),
        (
            "candidates.toml".into(),
            b"source = 'src/check.rs'\nevidence = 'evidence/result.txt'".to_vec(),
        ),
        (
            "evidence/result.txt".into(),
            b"evidence/result.txt".to_vec(),
        ),
    ]);
    let mut dirty = clean.clone();
    dirty.insert(
        "evidence/result.txt".into(),
        b"VIBE_PRIVATE never-export".to_vec(),
    );
    let shared = "vibevm/workflows/start";
    assert!(
        check(shared, Shared, None, clean.clone())
            .unwrap()
            .is_publishable()
    );
    assert!(
        !check(".vibe/workflows/me", Private, None, dirty.clone())
            .unwrap()
            .is_publishable()
    );
    for p in ["elsewhere", "untracked"] {
        assert!(
            check(p, Custom, Some(&project), clean.clone())
                .unwrap()
                .is_publishable()
        );
        assert_eq!(
            check(p, Custom, Some(&project), dirty.clone())
                .err()
                .unwrap()
                .code,
            SecretDetected
        );
    }
    assert_eq!(
        check(shared, Shared, None, dirty.clone())
            .err()
            .unwrap()
            .code,
        SecretDetected
    );
    for value in [
        "VIBE_PRIVATE never-export",
        "-----BEGIN RSA PRIVATE KEY-----",
        r#"{"ToKeN":"xyz"}"#,
        "Authorization: Bearer abc",
        "API_KEY = secret",
        "password: x",
        "secret = x",
    ] {
        let mut b = clean.clone();
        b.insert("receipt.json".into(), value.as_bytes().into());
        assert_eq!(
            check(shared, Shared, None, b).err().unwrap().code,
            SecretDetected
        );
    }
    for (p, k, g) in [
        (".vibe/workflows/forced", Private, None),
        ("elsewhere", Custom, None),
        ("vibevm/VIBESPECS/own", Custom, Some(&project)),
        ("custom-specs/unit", Custom, Some(&project)),
        ("vibevm/vibedeps/x", Custom, Some(&project)),
        ("vibevm/workflows/ignored", Shared, None),
        ("vibevm/workflows/mixed", Shared, None),
        ("vibevm/workflows/with-child", Shared, None),
    ] {
        assert_eq!(
            check(p, k, g, clean.clone()).err().unwrap().code,
            UnsafePath,
            "{p}"
        );
    }
    let single = Bundle::from([("workflow.toml".into(), b"revision=2".to_vec())]);
    assert!(
        check("vibevm/workflows/mixed", Shared, None, single.clone())
            .unwrap()
            .is_publishable()
    );
    assert!(
        !check("custom[A]", Custom, Some(&project), dirty.clone())
            .unwrap()
            .is_publishable()
    );
    for key in [
        "../leak",
        "Evidence/result.txt",
        "/bad",
        "evidence/a\\b",
        "C:/drive",
    ] {
        let mut b = clean.clone();
        b.insert(key.into(), vec![]);
        assert_eq!(
            check(shared, Shared, None, b).err().unwrap().code,
            UnsafePath,
            "{key}"
        );
    }
    for (path, bytes) in [("evidence/opaque", vec![255]), ("other.txt", vec![])] {
        let mut b = clean.clone();
        b.insert(path.into(), bytes);
        assert_eq!(
            check(shared, Shared, None, b).err().unwrap().code,
            SecretDetected
        );
    }
    let capability = check(shared, Shared, None, clean.clone()).unwrap();
    put(
        &root,
        ".gitignore",
        &[ignore.as_slice(), b"vibevm/workflows/start/\n"].concat(),
    );
    assert_eq!(
        capability
            .install::<()>(|_, _, _| panic!("stale exposure installed"))
            .err()
            .unwrap()
            .code,
        UnsafePath
    );
    put(&root, ".gitignore", ignore);
    assert!(!root.join(shared).exists());
    let path = root.join(shared);
    fs::create_dir(&path).unwrap();
    let cap = check(shared, Shared, None, clean.clone()).unwrap();
    fs::rename(&path, root.join("old")).unwrap();
    fs::create_dir(&path).unwrap();
    assert_eq!(
        cap.install::<()>(|_, _, _| panic!("changed parent installed"))
            .err()
            .unwrap()
            .code,
        UnsafePath
    );
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, path.join("evidence")).unwrap();
        assert_eq!(
            check(shared, Shared, None, clean.clone())
                .err()
                .unwrap()
                .code,
            UnsafePath
        );
    }
    #[cfg(windows)]
    {
        if std::os::windows::fs::symlink_dir(&outside, path.join("evidence")).is_ok() {
            assert_eq!(
                check(shared, Shared, None, clean.clone())
                    .err()
                    .unwrap()
                    .code,
                UnsafePath
            );
        }
    }
    assert!(!path.join("workflow.toml").exists());
    assert_eq!(fs::read(outside.join("result.txt")).unwrap(), b"sentinel");
    assert_eq!(fs::read(root.join(".git/index")).unwrap(), index);
    for name in indexed {
        assert_eq!(fs::read(root.join(name)).unwrap(), b"tracked");
    }
    let external = Project::open(&outside).unwrap();
    let pinned = external.root_dir().unwrap();
    assert!(
        !preflight(&project, &pinned, "local", Custom, Some(&external), dirty)
            .unwrap()
            .is_publishable()
    );
    assert_eq!(
        preflight(
            &external,
            &pinned,
            "vibevm/workflows/session",
            Shared,
            Some(&external),
            clean
        )
        .err()
        .unwrap()
        .code,
        UnsafePath
    );
}
