//! Inspect a concrete prior tag before any remote mutation.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-PUBLISH-GATE");

use std::{fs, path::Path, process::Command};
use vibe_core::cancellation::CancellationToken;
use vibe_publish::{
    CreateOpts, DirectRepoCreator, PublishConfig, PublishError, Publisher, RepoCreator, RepoInfo,
    ValidatedOrg,
};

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
    String::from_utf8(out.stdout).unwrap().trim_end().to_owned()
}

fn manifest(dir: &Path, version: &str) {
    fs::write(
        dir.join("vibe.toml"),
        format!("[package]\ngroup='org.acme'\nname='auth'\nkind='flow'\nversion='{version}'\n"),
    )
    .unwrap();
}

struct Hosted(String);
impl RepoCreator for Hosted {
    fn host_name(&self) -> &str {
        "example.test"
    }
    fn repo_exists(&self, _: &ValidatedOrg, _: &str) -> Result<bool, PublishError> {
        Ok(true)
    }
    fn create_repo(
        &self,
        _: &ValidatedOrg,
        _: &str,
        _: &CreateOpts,
    ) -> Result<RepoInfo, PublishError> {
        panic!("unexpected repository creation")
    }
    fn push_url(&self, _: &ValidatedOrg, _: &str) -> String {
        self.0.clone()
    }
}

const APPROVED: &str = "<spec xmlns=\"https://vibevm.org/spec/1\"><New title=\"N\"/></spec>";
#[test]
fn gate_before_git_effects() {
    #[cfg(unix)]
    if let Some(mode) = std::env::var_os("GATE_FIXTURE_MODE") {
        return intercepted(mode.to_str().unwrap());
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let repo = root.join("remote.git");
    let src = root.join("source");
    git(root, &["init", "--bare", "remote.git"]);
    git(root, &["init", "source"]);
    git(&src, &["config", "user.name", "Fixture"]);
    git(&src, &["config", "user.email", "fixture@example.test"]);
    let config = PublishConfig::with_defaults(src.clone(), "https://example.test/org".into());
    let url = repo.to_str().unwrap();
    let direct = DirectRepoCreator::new(url);
    let publisher = Publisher::new(&direct);
    let run =
        |allow| publisher.publish_with_anchor_policy(&config, &CancellationToken::default(), allow);
    let refs = || git(&repo, &["show-ref"]);
    manifest(&src, "1.0.0");
    assert!(run(false).unwrap().1.is_none());
    fs::create_dir(src.join("spec")).unwrap();
    for (version, doc) in [
        ("0.9.0", APPROVED),
        (
            "0.10.0",
            "<spec xmlns=\"https://vibevm.org/spec/1\"><Old title=\"O\"/></spec>",
        ),
    ] {
        manifest(&src, version);
        fs::write(src.join("spec/D.xml"), doc).unwrap();
        git(&src, &["add", "-A"]);
        git(&src, &["commit", "-m", version]);
        git(&src, &["tag", "-a", &format!("v{version}"), "-m", version]);
    }
    git(&src, &["push", "--tags", url]);
    manifest(&src, "1.0.0");
    fs::write(src.join("spec/D.xml"), APPROVED).unwrap();
    let before = refs();
    let failure = |err| match err {
        PublishError::AnchorBreaking(report) => {
            assert_eq!(report.baseline, "org.acme/auth@0.10.0");
            assert!(report.text().contains("#Old removed-without-tombstone"));
            report.text()
        }
        other => panic!("unexpected: {other}"),
    };
    let report = failure(run(false).unwrap_err());
    let mut dry = config.clone();
    dry.dry_run = true;
    assert_eq!(report, failure(publisher.publish(&dry).unwrap_err()));
    assert_eq!(
        report,
        failure(
            Publisher::new(&Hosted(url.into()))
                .publish(&config)
                .unwrap_err()
        )
    );
    assert_eq!(refs(), before);
    let missing = DirectRepoCreator::new("http://test:fixture-secret@127.0.0.1:1/missing");
    let err = Publisher::new(&missing)
        .publish_with_anchor_policy(&config, &Default::default(), true)
        .unwrap_err();
    assert!(matches!(err, PublishError::AnchorBaselineUnavailable));
    assert!(!format!("{err} {err:?}").contains("fixture-secret"));
    #[cfg(unix)]
    for mode in ["cancel", "move", "edit"] {
        wrapped(root, mode);
    }
    #[cfg(not(unix))]
    assert_eq!(run(true).unwrap().1.unwrap().text(), report);
    assert_eq!(git(&repo, &["show", "v1.0.0:spec/D.xml"]), APPROVED);
}

#[cfg(unix)]
fn wrapped(root: &Path, mode: &str) {
    use std::{env, os::unix::fs::PermissionsExt};
    let real = env::split_paths(&env::var_os("PATH").unwrap())
        .map(|p| p.join("git"))
        .find(|p| p.is_file())
        .unwrap();
    let wrapper = root.join("git");
    fs::write(&wrapper, r#"#!/bin/sh
case "$1:$2:$GATE_FIXTURE_MODE" in
  fetch:*:cancel) echo $$ > "$GATE_ROOT/pid"; exec sleep 30;;
  fetch:*:move) "$REAL_GIT" -C "$GATE_ROOT/source" tag -fa v0.10.0 -m moved && "$REAL_GIT" -C "$GATE_ROOT/source" push -f "$GATE_ROOT/remote.git" refs/tags/v0.10.0 || exit 1;;
  ls-remote:--:edit) printf changed > "$GATE_ROOT/source/spec/D.xml";;
esac
exec "$REAL_GIT" "$@"
"#).unwrap();
    fs::set_permissions(wrapper, fs::Permissions::from_mode(0o755)).unwrap();
    let status = Command::new(env::current_exe().unwrap())
        .args(["--exact", "gate_before_git_effects"])
        .env(
            "PATH",
            format!("{}:{}", root.display(), env::var("PATH").unwrap()),
        )
        .env("REAL_GIT", real)
        .env("GATE_ROOT", root)
        .env("GATE_FIXTURE_MODE", mode)
        .status()
        .unwrap();
    assert!(status.success(), "{mode}");
}

#[cfg(unix)]
fn intercepted(mode: &str) {
    use std::{
        thread,
        time::{Duration, Instant},
    };
    let root = std::path::PathBuf::from(std::env::var_os("GATE_ROOT").unwrap());
    let repo = root.join("remote.git");
    let host = DirectRepoCreator::new(repo.to_str().unwrap());
    let config = PublishConfig::with_defaults(root.join("source"), String::new());
    let token = CancellationToken::new();
    let pid = root.join("pid");
    let signal = token.clone();
    let cancel = (mode == "cancel").then(|| {
        thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(8);
            while !pid.exists() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(5));
            }
            signal.cancel();
            fs::read_to_string(pid).unwrap()
        })
    });
    let refs = || git(&repo, &["show-ref", "main", "v1.0.0"]);
    let before = refs();
    let result = Publisher::new(&host).publish_with_anchor_policy(&config, &token, true);
    if let Some(cancel) = cancel {
        let pid = cancel.join().unwrap();
        assert!(
            matches!(result, Err(PublishError::Cancelled { ref release_push, ref repository_creation, .. }) if release_push == "not-started" && repository_creation == "not-started")
        );
        assert!(
            !Command::new("kill")
                .args(["-0", pid.trim()])
                .output()
                .unwrap()
                .status
                .success()
        );
    } else if mode == "edit" {
        let report = result.unwrap().1.unwrap();
        assert!(report.text().contains("#Old removed-without-tombstone"));
        assert_eq!(report.errors(), 1);
        assert_eq!(
            fs::read_to_string(config.source_dir.join("spec/D.xml")).unwrap(),
            "changed"
        );
        return;
    } else {
        assert!(matches!(
            result,
            Err(PublishError::AnchorBaselineUnavailable)
        ));
    }
    assert_eq!(refs(), before);
}
