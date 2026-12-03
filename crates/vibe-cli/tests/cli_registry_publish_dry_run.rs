mod common;

use common::UserScratch;
use std::{fs, process::Output};

fn publish(json: bool, extra: &[&str]) -> Output {
    let root = tempfile::tempdir().unwrap();
    let project = root.path().join("project");
    let package = root.path().join("notes");
    fs::create_dir(&project).unwrap();
    fs::create_dir(&package).unwrap();
    fs::write(project.join("vibe.toml"), "[project]\nname='publisher'\nversion='0.1.0'\n[[registry]]\nname='acme'\nurl='https://github.com/acme'\n").unwrap();
    fs::write(
        package.join("vibe.toml"),
        "[package]\ngroup='org.acme'\nname='notes'\nkind='flow'\nversion='0.1.0'\n",
    )
    .unwrap();
    fs::write(package.join("payload"), "hello\n").unwrap();
    let user = UserScratch::new();
    let mut command = user.vibe();
    command
        .env("HOME", root.path())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", root.path().join("no-gitconfig"))
        .env("GIT_ALLOW_PROTOCOL", "file")
        .env_remove("VIBEVM_PUBLISH_TOKEN")
        .env_remove("VIBEVM_PUBLISH_TOKEN_GITHUB")
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env("https_proxy", "http://127.0.0.1:9");
    if json {
        command.arg("--json");
    }
    command
        .args(["registry", "publish"])
        .arg(package)
        .arg("--path")
        .arg(project)
        .args(extra)
        .output()
        .unwrap()
}

#[test]
fn dry_run_without_token_requires_a_successful_lookup() {
    for json in [false, true] {
        let output = publish(json, &["--dry-run", "--allow-breaking-anchors"]);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("replay-target-not-found"));
        for stream in [&output.stdout, &output.stderr] {
            let text = String::from_utf8_lossy(stream);
            assert!(
                !text.contains("anchor_compat") && !text.contains("anchor-compat"),
                "{text}"
            );
            assert!(
                !text.contains("would push") && !text.contains("unchecked"),
                "{text}"
            );
        }
    }
}

#[test]
fn publish_without_token_still_refuses() {
    let output = publish(false, &[]);
    assert!(!output.status.success());
    let stderr = std::str::from_utf8(&output.stderr).unwrap();
    assert!(
        stderr.contains("no token available for host `github.com`"),
        "{stderr}"
    );
}
