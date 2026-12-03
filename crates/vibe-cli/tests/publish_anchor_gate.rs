//! A publish waiver applies to a completed comparison, not to baseline discovery.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-PUBLISH-GATE");

use std::{fs, path::Path, process::Output};
use vibe_test_support::UserScratch;

fn file_url(path: &Path) -> String {
    format!(
        "file:///{}",
        path.to_string_lossy()
            .replace('\\', "/")
            .trim_start_matches('/')
    )
}

fn package(root: &Path, version: &str, section: &str) {
    fs::create_dir_all(root.join("vibevm/vibespecs")).unwrap();
    fs::write(
        root.join("vibe.toml"),
        format!("[package]\ngroup='org.acme'\nname='auth'\nkind='flow'\nversion='{version}'\n"),
    )
    .unwrap();
    fs::write(
        root.join("vibevm/vibespecs/D.xml"),
        format!(
            r#"<spec xmlns="https://vibevm.org/spec/1"><title id="root">D</title>{section}</spec>"#
        ),
    )
    .unwrap();
}

fn json(out: &Output, code: i32) -> serde_json::Value {
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-PUBLISH-GATE")]
fn publish_flag_waives_rows_not_lookup() {
    let user = UserScratch::new();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let src = root.join("source");
    let local = root.join("registry");
    fs::create_dir(&local).unwrap();
    fs::write(root.join("vibe.toml"), format!("[project]\nname='publisher'\nversion='1.0.0'\n[[registry]]\nname='local'\ntype='localdir'\nurl='{}'\n", file_url(&local))).unwrap();
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .current_dir(root)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        out.stdout
    };
    git(&["init", "--bare", "remote.git"]);
    let refs = || git(&["-C", "remote.git", "for-each-ref"]);
    let url = file_url(&root.join("remote.git"));
    let run = |nested: bool, args: &[&str]| {
        let mut cmd = user.vibe();
        cmd.current_dir(root)
            .env("GIT_ALLOW_PROTOCOL", "file")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", root.join("no-gitconfig"));
        if nested {
            cmd.arg("registry");
        }
        cmd.arg("publish").args(args).output().unwrap()
    };
    for nested in [false, true] {
        let help = run(nested, &["--help"]);
        assert!(
            help.status.success()
                && String::from_utf8_lossy(&help.stdout).contains("--allow-breaking-anchors")
        );
        let publish = |extra: &[&str]| {
            let mut args = vec!["source"];
            if nested {
                args.extend(["--registry", "local"]);
            } else {
                args.extend(["--repo-url", &url]);
            }
            args.extend_from_slice(extra);
            run(nested, &args)
        };
        package(&src, "1.0.0", r#"<Old title="Old"/>"#);
        assert!(
            json(&publish(&["--json"]), 0)
                .get("anchor_compat")
                .is_none()
        );
        package(
            &src,
            "1.1.0",
            r#"<Old title="Old"><status stage="impl" state="void"/></Old>"#,
        );
        let info = publish(&[]);
        assert!(info.status.success(), "{info:?}");
        let text = String::from_utf8(info.stdout).unwrap();
        assert!(
            text.contains("#Old removed-with-tombstone") && text.contains("errors=0 infos=1"),
            "{text}"
        );
        package(&src, "1.2.0", "");
        let before = refs();
        let refused = json(&publish(&["--json"]), 1);
        let comparison = &refused["anchor_compat"];
        assert_eq!(
            comparison["anchors"][0]["classification"],
            "removed-without-tombstone"
        );
        assert_eq!(comparison["baseline"], "org.acme/auth@1.1.0");
        assert_eq!(refs(), before);
        assert!(!local.join("org.acme/auth/v1.2.0").exists());
        assert_eq!(
            &json(&publish(&["--allow-breaking-anchors", "--json"]), 0)["anchor_compat"],
            comparison
        );
    }
    let before = refs();
    let missing = root.join("missing.git");
    for json in [false, true] {
        let missing_url = file_url(&missing);
        let mut args = vec![
            "source",
            "--repo-url",
            &missing_url,
            "--allow-breaking-anchors",
        ];
        if json {
            args.push("--json");
        }
        let out = run(false, &args);
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains("replay-target-not-found"));
        for stream in [&out.stdout, &out.stderr] {
            let text = String::from_utf8_lossy(stream);
            assert!(
                !text.contains("anchor_compat") && !text.contains("anchor-compat"),
                "{text}"
            );
        }
        assert!(!missing.exists());
        assert_eq!(refs(), before);
    }
}
