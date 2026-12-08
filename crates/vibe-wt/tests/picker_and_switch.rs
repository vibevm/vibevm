use std::{path::Path, process::Command};
use vibe_wt::{
    WtEnv,
    display::DisplayPolicy,
    forge::{Forge, ForgeError, HttpTransport, Project, Reply},
    ops_switch::{SwitchOptions, SwitchRuntime, run_switch_with_options},
    picker::run_picker,
};

#[test]
fn picker_refuses_before_discovery_or_terminal_setup() {
    for display in [DisplayPolicy::Plain, DisplayPolicy::Json] {
        let error = run_picker(
            Path::new("missing-directory"),
            &WtEnv::empty(),
            display,
            false,
            &|_| panic!("must not probe locks"),
        )
        .unwrap_err();
        let text = error.to_string();
        assert!(
            text.contains("vwt list --json") && text.contains("vwt switch <branch>"),
            "{text}"
        );
        #[cfg(not(feature = "tui"))]
        assert!(matches!(
            error,
            vibe_wt::WtError::FeatureUnavailable { feature: "tui", .. }
        ));
    }
    use std::io::IsTerminal;
    if !std::io::stdin().is_terminal() {
        assert!(
            run_picker(
                Path::new("."),
                &WtEnv::empty(),
                DisplayPolicy::Rich,
                false,
                &|_| panic!()
            )
            .is_err()
        );
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).trim().to_owned()
}
struct Fake(String);
impl HttpTransport for Fake {
    fn get(
        &self,
        url: &url::Url,
        _: &str,
        _: Option<&vibe_wt::env::SecretToken>,
    ) -> Result<Reply, ForgeError> {
        assert_eq!(
            url.as_str(),
            "https://api.gitverse.ru/repos/test/demo/pulls/7"
        );
        Ok(Reply {
            status: 200,
            location: None,
            body: serde_json::to_vec(&serde_json::json!({"head":{"sha":self.0,"ref":"topic","repo":{"clone_url":"https://gitverse.ru/fork/demo.git"}}}))
                .unwrap(),
        })
    }
}
#[test]
fn fetches_verified_review_then_allocates_and_hydrates() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("demo");
    std::fs::create_dir(&repo).unwrap();
    for cmd in [
        &["init", "-q", "-b", "main"][..],
        &["config", "user.name", "Test"],
        &["config", "user.email", "tester@example.invalid"],
        &["commit", "--allow-empty", "-qm", "base"],
        &["remote", "add", "origin", "."],
        &["update-ref", "refs/pull/7/head", "HEAD"],
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ],
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    ] {
        git(&repo, cmd);
    }
    std::fs::write(repo.join(".gitignore"), "artifact/\n").unwrap();
    std::fs::write(repo.join(".worktreeinclude"), "artifact/\n").unwrap();
    std::fs::create_dir(repo.join("artifact")).unwrap();
    std::fs::write(repo.join("artifact/data"), b"cached").unwrap();
    let project = Project::new(
        Forge::GitVerse,
        "https://gitverse.ru/test/demo",
        "https://api.gitverse.ru",
    )
    .unwrap();
    let fake = Fake(git(&repo, &["rev-parse", "HEAD"]));
    let rt = SwitchRuntime {
        provider: Some(&project),
        http: Some(&fake),
        ..Default::default()
    };
    let opts = SwitchOptions {
        target: "https://gitverse.ru/test/demo/pulls/7".into(),
        path: Some(tmp.path().join("review")),
        create: true,
        ..Default::default()
    };
    let wrong = Fake("1".repeat(40));
    let err = run_switch_with_options(
        &repo,
        &WtEnv::empty(),
        &opts,
        &SwitchRuntime {
            http: Some(&wrong),
            ..rt
        },
    )
    .unwrap_err();
    assert!(err.to_string().contains("changed"));
    assert!(!tmp.path().join("review").exists());
    assert!(git(&repo, &["for-each-ref", "refs/vwt/fetch"]).is_empty());
    let report = run_switch_with_options(&repo, &WtEnv::empty(), &opts, &rt).unwrap();
    assert!(report.created && report.slot.is_some());
    assert_eq!(git(&report.target_path, &["rev-parse", "HEAD"]), fake.0);
    assert_eq!(
        std::fs::read(report.target_path.join("artifact/data")).unwrap(),
        b"cached"
    );
    assert_eq!(
        git(&repo, &["rev-parse", "refs/remotes/origin/pr/7"]),
        fake.0
    );
    // A missing synthetic ref may use the host-validated fork URL. Remap the
    // exact test URL to the local repository so this never contacts a forge.
    git(&repo, &["update-ref", "-d", "refs/pull/7/head"]);
    git(&repo, &["branch", "topic", "HEAD"]);
    let local = url::Url::from_directory_path(&repo).unwrap();
    git(
        &repo,
        &[
            "config",
            &format!("url.{local}.insteadOf"),
            "https://gitverse.ru/fork/demo.git",
        ],
    );
    let again = run_switch_with_options(
        &repo,
        &WtEnv::empty(),
        &SwitchOptions {
            target: "pr:7".into(),
            ..Default::default()
        },
        &rt,
    )
    .unwrap();
    assert!(!again.created);
    assert_eq!(again.target_path, report.target_path);
}
#[test]
fn offline_review_refuses_without_even_discovering_a_repository() {
    let opts = SwitchOptions {
        target: "mr:42".into(),
        ..Default::default()
    };
    let e = run_switch_with_options(
        Path::new("absent"),
        &WtEnv::empty(),
        &opts,
        &SwitchRuntime {
            offline: true,
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(e.to_string().contains("offline"));
}
