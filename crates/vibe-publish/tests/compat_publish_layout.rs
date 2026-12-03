//! Compare with the predecessor in the target tree before writing a release.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-PUBLISH-GATE");

use std::{fs, path::Path, process::Command};
use vibe_publish::{PublishError, layout_publish::*};

const DOC: &str = "vibevm/vibespecs/D.xml";
const OLD: &str = "org.acme/auth/v1.0.0";
const NEW: &str = "org.acme/auth/v1.1.0";

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().into()
}

fn package(dir: &Path, version: &str, anchor: &str) -> String {
    let doc =
        format!(r#"<spec xmlns="https://vibevm.org/spec/1"><{anchor} title="Section"/></spec>"#);
    fs::create_dir_all(dir.join("vibevm/vibespecs")).unwrap();
    fs::write(dir.join(DOC), &doc).unwrap();
    fs::write(
        dir.join("vibe.toml"),
        format!("[package]\ngroup='org.acme'\nname='auth'\nkind='flow'\nversion='{version}'\n"),
    )
    .unwrap();
    doc
}

fn config(root: &Path, target: LayoutTarget) -> LayoutPublishConfig {
    LayoutPublishConfig {
        source_dir: root.join("source"),
        target,
        registry: LayoutRegistry {
            name: "layout".into(),
            url: "file:///fixture".into(),
        },
        replace: false,
        dry_run: false,
    }
}

fn refused(err: PublishError) -> String {
    match err {
        PublishError::AnchorBreaking(report) => report.text(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn layout_gate_checks_target_tree() {
    #[cfg(unix)]
    if let Some(root) = std::env::var_os("LAYOUT_RACE_ROOT") {
        return race_child(Path::new(&root));
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let token = Default::default();
    let local = |dir: &str| LayoutTarget::Localdir {
        root: root.join(dir),
    };
    package(&root.join("source"), "1.1.0", "Next");
    let mut missing = config(root, local("missing"));
    missing.dry_run = true;
    assert!(matches!(
        publish_with_anchor_policy(&missing, &token, true),
        Err(PublishError::AnchorBaselineUnavailable)
    ));
    fs::create_dir(root.join("local")).unwrap();
    git(root, &["init", "-qb", "main", "wc"]);
    git(root, &["init", "-q", "--bare", "remote.git"]);
    for target in [
        local("local"),
        LayoutTarget::WorkingCopy {
            path: root.join("wc"),
        },
        remote(root),
    ] {
        let mut cfg = config(root, target);
        package(&cfg.source_dir, "1.0.0", "Plain");
        cfg.dry_run = true;
        assert!(
            publish_with_anchor_policy(&cfg, &token, false)
                .unwrap()
                .1
                .is_none()
        );
        cfg.dry_run = false;
        publish(&cfg, &token).unwrap();
        let snapshot = || {
            let target = read_target(&cfg.target).unwrap();
            (
                target.root().join(NEW).exists(),
                vibe_registry::compute_content_hash(&target.root().join("_index")).unwrap(),
            )
        };
        let before = snapshot();
        assert!(!before.0);
        let staged = package(&cfg.source_dir, "1.1.0", "Next");
        let report = refused(publish(&cfg, &token).unwrap_err());
        assert!(
            report.contains("#Plain removed-without-tombstone") && report.contains("#Next added")
        );
        cfg.dry_run = true;
        assert_eq!(refused(publish(&cfg, &token).unwrap_err()), report);
        assert_eq!(
            publish_with_anchor_policy(&cfg, &token, true)
                .unwrap()
                .1
                .unwrap()
                .text(),
            report
        );
        assert_eq!(snapshot(), before);
        cfg.dry_run = false;
        publish_with_anchor_policy(&cfg, &token, true).unwrap();
        let after = snapshot();
        assert_eq!(refused(publish(&cfg, &token).unwrap_err()), report);
        assert_eq!(snapshot(), after);
        let held = read_target(&cfg.target).unwrap();
        assert_eq!(
            fs::read_to_string(held.root().join(NEW).join(DOC)).unwrap(),
            staged
        );
        if matches!(cfg.target, LayoutTarget::Localdir { .. }) {
            package(&cfg.source_dir, "1.1.1", "Next");
            fs::write(cfg.source_dir.join("vibevm/vibespecs/E.xml"), &staged).unwrap();
            cfg.dry_run = true;
            let info = publish_with_anchor_policy(&cfg, &token, false)
                .unwrap()
                .1
                .unwrap();
            assert_eq!(info.errors(), 0);
            assert!(info.text().contains("E#Next added"));
            fs::remove_file(cfg.source_dir.join("vibevm/vibespecs/E.xml")).unwrap();
            package(&cfg.source_dir, "1.1.0", "Next");
            package(&held.root().join(OLD), "0.9.9", "Plain");
            assert!(matches!(
                publish_with_anchor_policy(&cfg, &token, true),
                Err(PublishError::AnchorBaselineUnavailable)
            ));
        }
    }
    #[cfg(unix)]
    for allow in [false, true] {
        race(allow);
    }
}

fn remote(root: &Path) -> LayoutTarget {
    LayoutTarget::Monorepo {
        url: root.join("remote.git").to_str().unwrap().into(),
        branch: "main".into(),
    }
}

#[cfg(unix)]
fn race(allow: bool) {
    use std::{env, os::unix::fs::PermissionsExt};
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    git(root, &["init", "-q", "--bare", "remote.git"]);
    git(root, &["init", "-qb", "main", "writer"]);
    let writer = root.join("writer");
    git(&writer, &["config", "user.name", "Fixture"]);
    git(&writer, &["config", "user.email", "fixture@example.test"]);
    git(&writer, &["remote", "add", "origin", "../remote.git"]);
    for (version, anchor, dest) in [("1.0.0", "Plain", "main"), ("1.0.9", "Winner", "prepared")] {
        package(
            &writer.join(format!("org.acme/auth/v{version}")),
            version,
            anchor,
        );
        git(&writer, &["add", "."]);
        git(&writer, &["commit", "-qm", version]);
        git(
            &writer,
            &["push", "origin", &format!("HEAD:refs/heads/{dest}")],
        );
    }
    let original = package(&root.join("source"), "1.1.0", "Plain");
    let real = env::split_paths(&env::var_os("PATH").unwrap())
        .map(|p| p.join("git"))
        .find(|p| p.is_file())
        .unwrap();
    // A Git-backed temp directory exposes the staged payload's hash probe.
    fs::create_dir(root.join("temp")).unwrap();
    git(root, &["init", "-q", "temp"]);
    let wrapper = root.join("git");
    fs::write(
        &wrapper,
        r#"#!/bin/sh
set -e
case "$1:$2:$3" in
  -C:*/payload-0:check-ignore) printf changed > "$LAYOUT_RACE_ROOT/source/vibevm/vibespecs/D.xml";;
  commit:*|push:*) echo "$1" >> "$LAYOUT_RACE_ROOT/calls";;
esac
if [ "$1" = push ] && [ ! -f "$LAYOUT_RACE_ROOT/moved" ]; then
  "$REAL_GIT" -C "$LAYOUT_RACE_ROOT/remote.git" update-ref refs/heads/main refs/heads/prepared
  touch "$LAYOUT_RACE_ROOT/moved"
fi
exec "$REAL_GIT" "$@"
"#,
    )
    .unwrap();
    fs::set_permissions(wrapper, fs::Permissions::from_mode(0o755)).unwrap();
    let status = Command::new(env::current_exe().unwrap())
        .args(["--exact", "layout_gate_checks_target_tree"])
        .env(
            "PATH",
            format!("{}:{}", root.display(), env::var("PATH").unwrap()),
        )
        .env("TMPDIR", root.join("temp"))
        .env("REAL_GIT", real)
        .env("LAYOUT_RACE_ROOT", root)
        .env("LAYOUT_ALLOW", allow.to_string())
        .status()
        .unwrap();
    assert!(status.success());
    let calls = fs::read_to_string(root.join("calls")).unwrap();
    let repo = root.join("remote.git");
    assert_eq!(
        fs::read_to_string(root.join("source").join(DOC)).unwrap(),
        "changed"
    );
    if allow {
        assert_eq!(calls, "commit\npush\ncommit\npush\n");
        assert_eq!(
            git(&repo, &["show", &format!("main:{NEW}/{DOC}")]),
            original
        );
    } else {
        assert_eq!(calls, "commit\npush\n");
        assert_eq!(
            git(&repo, &["rev-parse", "main"]),
            git(&repo, &["rev-parse", "prepared"])
        );
    }
}

#[cfg(unix)]
fn race_child(root: &Path) {
    let allow = std::env::var("LAYOUT_ALLOW").unwrap() == "true";
    let result =
        publish_with_anchor_policy(&config(root, remote(root)), &Default::default(), allow);
    let report = if allow {
        let (out, report) = result.unwrap();
        assert!(out.retried);
        report.unwrap().text()
    } else {
        refused(result.unwrap_err())
    };
    assert!(
        report.contains("org.acme/auth@1.0.9")
            && report.contains("#Winner removed-without-tombstone")
            && report.contains("#Plain added"),
        "{report}"
    );
}
