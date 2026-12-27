#![deny(unsafe_code)]
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn git(path: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(path)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().into()
}
struct Fixture {
    temp: tempfile::TempDir,
    repo: PathBuf,
    wt: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        let wt = temp.path().join("topic");
        fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "Tester"]);
        git(&repo, &["config", "user.email", "test@example.invalid"]);
        git(&repo, &["commit", "--allow-empty", "-qm", "initial"]);
        git(
            &repo,
            &["worktree", "add", "-b", "topic", wt.to_str().unwrap()],
        );
        fs::create_dir(wt.join("child")).unwrap();
        fs::write(wt.join("keep"), "precious").unwrap();
        Self { temp, repo, wt }
    }
    fn run(&self, cwd: &Path, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_vwt"))
            .current_dir(cwd)
            .env("HOME", self.temp.path())
            .env("XDG_CONFIG_HOME", self.temp.path())
            .env("VWT_DIRECTIVE_CD_FILE", self.temp.path().join("cd"))
            .env_remove("VWT_SHELL_CWD")
            .env_remove("VWT_CONFIG_PATH")
            .args(args)
            .output()
            .unwrap()
    }
    fn refused(&self, cwd: &Path, args: &[&str]) {
        let before = git(&self.repo, &["worktree", "list", "--porcelain"]);
        let out = self.run(cwd, args);
        assert!(!out.status.success());
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(text.contains("current-worktree"), "{text}");
        assert_eq!(fs::read(self.wt.join("keep")).unwrap(), b"precious");
        assert_eq!(
            git(&self.repo, &["worktree", "list", "--porcelain"]),
            before
        );
        assert!(git(&self.repo, &["for-each-ref", "refs/vwt/backup"]).is_empty());
        assert!(!self.temp.path().join("cd").exists());
        assert!(!self.repo.join(".git/vwt/trash").exists());
    }
}
#[test]
fn direct_remove_refuses_all_current_selectors_and_force_flags() {
    let f = Fixture::new();
    for selector in [None, Some("@"), Some("."), Some("topic"), f.wt.to_str()] {
        for cwd in [&f.wt, &f.wt.join("child")] {
            // A literal dot is a root-path selector, not a subtree selector.
            if selector == Some(".") && cwd != &f.wt {
                continue;
            }
            let mut args = vec!["remove"];
            args.extend(selector);
            args.extend([
                "--force",
                "--force-delete",
                "--yes",
                "--no-cd",
                "--foreground",
                "--purge-now",
            ]);
            f.refused(cwd, &args);
            args.push("--json");
            f.refused(cwd, &args);
        }
    }
    f.refused(
        &f.wt,
        &["-C", f.repo.to_str().unwrap(), "remove", "topic", "--force"],
    );
    f.refused(
        &f.repo,
        &["-C", f.wt.to_str().unwrap(), "remove", "--force"],
    );
    let preview = f.run(&f.wt, &["remove", "--force", "--dry-run", "--json"]);
    assert!(
        preview.status.success(),
        "{}",
        String::from_utf8_lossy(&preview.stderr)
    );
    let sibling = f.temp.path().join("topic-sibling");
    fs::create_dir(&sibling).unwrap();
    let out = f.run(
        &sibling,
        &[
            "-C",
            f.repo.to_str().unwrap(),
            "remove",
            "topic",
            "--force",
            "--foreground",
        ],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!f.wt.exists());
}
#[cfg(unix)]
#[test]
fn symlink_alias_of_current_checkout_refuses() {
    let f = Fixture::new();
    let alias = f.temp.path().join("alias");
    std::os::unix::fs::symlink(&f.wt, &alias).unwrap();
    f.refused(&alias, &["remove", "topic", "--force"]);
}

#[test]
fn recursive_ancestor_refuses_before_removing_any_sibling() {
    let f = Fixture::new();
    // Register a family with two logical children, physically outside the parent.
    let env = vibe_wt::WtEnv::empty();
    let add = |name: &str| {
        vibe_wt::run_switch(
            &f.wt,
            &env,
            &vibe_wt::SwitchOptions {
                target: name.into(),
                child: true,
                create: true,
                no_cd: true,
                ..Default::default()
            },
        )
        .unwrap()
        .target_path
    };
    let first = add("first");
    let current = add("current");
    f.refused(
        &current,
        &[
            "remove",
            "topic",
            "--recursive",
            "--force",
            "--force-delete",
            "--yes",
        ],
    );
    assert!(first.join(".git").is_file());
    assert!(current.join(".git").is_file());
}

#[test]
fn library_refusal_never_calls_removal_observer_or_initializes_family() {
    let f = Fixture::new();
    let called = std::cell::Cell::new(false);
    let observer = |_: &Path, _: &[PathBuf]| called.set(true);
    let common = f.repo.join(".git");
    let family_before = fs::read(common.join("vwt/family.json")).ok();
    let result = vibe_wt::ops_remove::run_remove_observed_with_purge(
        &f.wt,
        &vibe_wt::WtEnv::empty(),
        &vibe_wt::RemoveOptions {
            force: true,
            force_delete: true,
            no_cd: true,
            yes: true,
            foreground: true,
            ..Default::default()
        },
        None,
        true,
        Some(&observer),
    );
    assert!(
        matches!(result, Err(vibe_wt::WtError::SafetyGate { gate, .. }) if gate == "current-worktree")
    );
    assert!(!called.get());
    assert_eq!(fs::read(common.join("vwt/family.json")).ok(), family_before);
    assert_eq!(fs::read(f.wt.join("keep")).unwrap(), b"precious");
}
