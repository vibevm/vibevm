//! Real Git fixtures and a local fake launcher witness the worktree lease boundary.
#![cfg(unix)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT");
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::TempDir;
fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).trim().to_owned()
}
fn ok(o: Output) -> Output {
    assert!(
        o.status.success(),
        "{}\n{}",
        text(&o.stdout),
        text(&o.stderr)
    );
    o
}
fn latest_backup_ref(repo: &Path, branch: &str) -> String {
    let prefix = format!("refs/vwt/backup/{branch}/");
    git(repo, &["for-each-ref", "--format=%(refname)", &prefix])
        .lines()
        .rfind(|line| line.starts_with(&prefix))
        .expect("missing backup ref")
        .to_owned()
}

fn git(dir: &Path, args: &[&str]) -> String {
    text(
        &ok(Command::new("git")
            .current_dir(dir)
            .args(args)
            .output()
            .unwrap())
        .stdout,
    )
}
struct Fixture {
    _temp: TempDir,
    home: PathBuf,
    repo: PathBuf,
    settings: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let repo = home.join("repo");
        let settings = home.join("settings");
        fs::create_dir(&repo).unwrap();
        fs::create_dir(&settings).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "Fixture"]);
        git(&repo, &["config", "user.email", "fixture@example.invalid"]);
        git(&repo, &["config", "commit.gpgsign", "false"]);
        git(&repo, &["commit", "--allow-empty", "-qm", "base"]);
        let script = home.join("probe.sh");
        fs::write(
            &script,
            r#"set -eu
pwd > "$HOME/launched"
printf '%s\n' "$@" > "$HOME/argv"
case "$ACTION" in
 commit|dirty-commit|diverge) printf 'content' > topic; git add topic; git commit -qm topic;;
esac
case "$ACTION" in
 dirty|dirty-commit|diverge) printf 'untracked' > extra;;
esac
case "$ACTION" in
 diverge|move-base) git -C "$BASE" commit --allow-empty -qm advance;;
 switch) git switch -qc other;;
 lock) printf 'content' > topic; git add topic; git commit -qm topic; touch "$(git rev-parse --git-path index.lock)";;
 interrupt) kill -INT $$;;
esac
exit "$CODE"
"#,
        )
        .unwrap();
        fs::write(
            settings.join("agents.toml"),
            format!(
                "[launchers.probe]\nkind='claude'\ncommand=['sh',{}]\n",
                serde_json::to_string(&script).unwrap()
            ),
        )
        .unwrap();
        Self {
            _temp: temp,
            home,
            repo,
            settings,
        }
    }
    fn invoke(&self, args: &[&str], action: &str, code: u8) -> Output {
        Command::new(env!("CARGO_BIN_EXE_vibe"))
            .current_dir(&self.repo)
            .args(args)
            .env("VIBE_SETTINGS", &self.settings)
            .env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join("config"))
            .env("VWT_CONFIG_PATH", self.home.join("missing.toml"))
            .env("ACTION", action)
            .env("CODE", code.to_string())
            .env("BASE", &self.repo)
            .output()
            .unwrap()
    }
    fn launch(&self, args: &[&str], action: &str, code: u8) -> Output {
        self.invoke(&[&["agent", "probe"][..], args].concat(), action, code)
    }
    fn launched(&self) -> PathBuf {
        PathBuf::from(
            fs::read_to_string(self.home.join("launched"))
                .unwrap()
                .trim(),
        )
    }
    fn refs(&self) -> String {
        git(&self.repo, &["worktree", "list", "--porcelain"])
    }
}
#[test]
fn uwt_plus_wt_auto_petname_keep_and_named_worktree() {
    let f = Fixture::new();
    ok(f.launch(&["+wt", "+keep"], "", 0));
    let auto = f.launched();
    let branch = git(&auto, &["branch", "--show-current"]);
    assert!(branch.contains('-') && vibe_wt::is_valid_literal_branch_name(&branch));
    ok(f.invoke(&["wt", "agent", "probe", "+wt", "topic", "+keep"], "", 0));
    assert_ne!(f.launched(), auto);
    assert_eq!(git(&f.launched(), &["branch", "--show-current"]), "topic");
    let before = f.refs();
    ok(f.launch(&["+wt=topic", "+keep"], "", 0));
    assert_eq!(f.refs(), before);
}
#[test]
fn uwt_plus_ask_non_tty_degrades_to_keep_without_hanging() {
    let f = Fixture::new();
    let out = ok(f.launch(&["+wt=topic", "+ask"], "", 0));
    assert!(f.launched().is_dir());
    let diag = text(&out.stderr);
    for s in ["vwt merge", "vwt remove", f.launched().to_str().unwrap()] {
        assert!(diag.contains(s), "{diag}");
    }
    let out = ok(f.launch(&["+wt=untouched"], "", 0));
    assert!(!f.launched().exists());
    assert!(text(&out.stderr).contains("Auto-cleaned unchanged agent worktree"));
}
#[test]
fn uwt_preexisting_and_primary_refuse_remove_before_launch() {
    let f = Fixture::new();
    git(&f.repo, &["branch", "existing"]);
    for selector in ["+wt=main", "+wt=existing"] {
        for strategy in ["+remove", "+remove/force", "+merge/force"] {
            let out = f.launch(&[selector, strategy], "", 0);
            assert!(!out.status.success());
            assert!(
                text(&out.stderr).contains("before launch"),
                "{}",
                text(&out.stderr)
            );
            assert!(!f.home.join("launched").exists());
        }
    }
}
#[test]
fn uwt_plain_remove_keeps_unmerged_and_dirty_while_force_remove_retains_branch_and_backup() {
    let f = Fixture::new();
    for (name, action) in [("unmerged", "commit"), ("dirty", "dirty")] {
        assert!(
            !f.launch(&[&format!("+wt={name}"), "+remove"], action, 0)
                .status
                .success()
        );
        assert!(f.launched().is_dir());
    }
    let out = ok(f.launch(&["+wt=forced", "+remove/force"], "dirty-commit", 0));
    assert!(!f.launched().exists());
    let oid = git(&f.repo, &["rev-parse", "refs/heads/forced"]);
    assert!(text(&out.stderr).contains(&oid));
    assert_eq!(
        git(
            &f.repo,
            &[
                "show",
                &format!("{}:extra", latest_backup_ref(&f.repo, "forced"))
            ]
        ),
        "untracked"
    );
    ok(f.launch(&["+wt=clean", "+remove"], "", 0));
    assert!(!f.launched().exists());
}
#[test]
fn uwt_plain_merge_fast_forwards_and_force_merge_squashes_diverged_with_backup() {
    let f = Fixture::new();
    ok(f.launch(&["+wt=fast", "+merge"], "commit", 0));
    assert!(!f.launched().exists());
    assert_eq!(git(&f.repo, &["show", "HEAD:topic"]), "content");
    let f = Fixture::new();
    ok(f.launch(&["+wt=force", "+merge/force"], "diverge", 0));
    assert!(!f.launched().exists());
    assert_eq!(git(&f.repo, &["show", "HEAD:extra"]), "untracked");
    assert_eq!(
        git(
            &f.repo,
            &[
                "show",
                &format!("{}:extra", latest_backup_ref(&f.repo, "force"))
            ]
        ),
        "untracked"
    );
    assert_eq!(
        git(&f.repo, &["log", "-1", "--format=%s", "HEAD^"]),
        "advance"
    );
}
#[test]
fn uwt_nonzero_exit_keeps_on_plain_and_merge_force_while_remove_force_cleans_owned() {
    let f = Fixture::new();
    for (i, strategy) in ["+remove", "+merge", "+merge/force", "+ask", "+remove/force"]
        .iter()
        .enumerate()
    {
        let out = f.launch(&[&format!("+wt=tree{i}"), strategy], "", 37);
        assert_eq!(out.status.code(), Some(37), "{}", text(&out.stderr));
        assert_eq!(f.launched().exists(), *strategy != "+remove/force");
    }
    let out = f.launch(&["+wt=int", "+remove/force"], "interrupt", 0);
    assert_eq!(out.status.code(), Some(130));
    assert!(f.launched().exists());
}
#[test]
fn uwt_real_binary_delimiter_and_dry_run_create_zero_worktrees() {
    let f = Fixture::new();
    let before = f.refs();
    for (selector, kind) in [
        (vec!["+wt"], "create-auto"),
        (vec!["+wt", "name"], "create-or-open-named"),
        (vec!["+wtui"], "picker"),
    ] {
        for json in [true, false] {
            let mut args = selector.clone();
            args.push("--dry-run");
            if json {
                args.push("--json");
            }
            args.extend(["--", "--", "+mrege"]);
            let out = ok(f.launch(&args, "", 0));
            let plan: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(plan["worktree_target"], kind);
            assert!(plan["target_dir"].is_null());
            assert!(!f.repo.join(".git/vwt").exists());
            assert_eq!(plan["argv"].as_array().unwrap().last().unwrap(), "+mrege");
            assert_eq!(f.refs(), before);
            assert!(!f.home.join("launched").exists());
        }
    }
    for (args, expected) in [
        (vec!["--", "+keep"], "--\n+keep"),
        (vec!["+wt=name", "+keep", "--", "+keep"], "+keep"),
        (vec!["+wt=name", "+keep", "--", "--", "+keep"], "--\n+keep"),
    ] {
        ok(f.launch(&args, "", 0));
        assert_eq!(
            fs::read_to_string(f.home.join("argv")).unwrap().trim(),
            expected
        );
    }
}
#[test]
fn uwt_active_lock_refuses_both_merge_and_removal() {
    let f = Fixture::new();
    let base = git(&f.repo, &["rev-parse", "HEAD"]);
    for (selector, strategy) in [
        ("+wt=lockedmerge", "+merge/force"),
        ("+wt=lockedremove", "+remove/force"),
    ] {
        let out = f.launch(&[selector, strategy], "lock", 0);
        assert!(!out.status.success(), "{}", text(&out.stderr));
        assert_eq!(git(&f.repo, &["rev-parse", "HEAD"]), base);
        assert!(f.launched().is_dir());
    }
}
#[test]
fn uwt_base_drift_and_child_branch_switch_keep() {
    let f = Fixture::new();
    assert!(
        !f.launch(&["+wt=topic", "+merge"], "move-base", 0)
            .status
            .success()
    );
    assert!(f.launched().is_dir());
    let out = ok(f.launch(&["+wt=switch", "+remove/force"], "switch", 0));
    assert!(text(&out.stderr).contains("changed"));
    assert!(f.launched().is_dir());
}
