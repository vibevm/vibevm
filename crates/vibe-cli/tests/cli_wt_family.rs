//! End-to-end witnesses for deferred child launch and its pinned family lease.
#![cfg(unix)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::TempDir;
use vibe_wt::family::{FamilyDocument, FamilyStore, PendingPhase, TransferMode};

fn ok(out: Output) -> String {
    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim_end().to_owned()
}
fn git(path: &Path, args: &[&str]) -> String {
    ok(Command::new("git")
        .current_dir(path)
        .args(args)
        .output()
        .unwrap())
}
struct Fixture {
    temp: TempDir,
    root: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap().join("repo");
        fs::create_dir(&root).unwrap();
        git(&root, &["init", "-qb", "main"]);
        git(&root, &["config", "user.name", "Fixture"]);
        git(&root, &["config", "user.email", "test@example.invalid"]);
        git(&root, &["config", "commit.gpgsign", "false"]);
        fs::write(root.join("tracked"), "base").unwrap();
        git(&root, &["add", "tracked"]);
        git(&root, &["commit", "-qm", "base"]);
        let settings = temp.path().join("settings");
        fs::create_dir(&settings).unwrap();
        fs::write(
            settings.join("agents.toml"),
            format!(
                "[launchers.probe]\nkind='claude'\ncommand=['sh',{}]\n",
                serde_json::to_string(&temp.path().join("probe.sh")).unwrap()
            ),
        )
        .unwrap();
        Self { temp, root }
    }
    fn invoke(&self, parent: &Path, args: &[&str], script: &str) -> Output {
        fs::write(
            self.temp.path().join("probe.sh"),
            format!("set -eu\npwd > \"$HOME/launched\"\n{script}\n"),
        )
        .unwrap();
        Command::new(env!("CARGO_BIN_EXE_vibe"))
            .current_dir(parent)
            .args(args)
            .env("HOME", self.temp.path())
            .env("VIBE_SETTINGS", self.temp.path().join("settings"))
            .env("XDG_CONFIG_HOME", self.temp.path().join("config"))
            .env("VWT_CONFIG_PATH", self.temp.path().join("missing"))
            .env("VIBE", env!("CARGO_BIN_EXE_vibe"))
            .env("PARENT", parent)
            .env("ROOT", &self.root)
            .output()
            .unwrap()
    }
    fn launched(&self) -> PathBuf {
        fs::read_to_string(self.temp.path().join("launched"))
            .unwrap()
            .trim_end()
            .into()
    }
    fn linked(&self) -> PathBuf {
        let path = self.temp.path().join("linked");
        git(
            &self.root,
            &["worktree", "add", "-qb", "parent", path.to_str().unwrap()],
        );
        path
    }
    fn family(&self) -> FamilyDocument {
        FamilyStore::new(&self.root.join(".git")).read().unwrap()
    }
}
#[test]
fn wtf_agent_child_dry_run_json_is_pure_and_reports_parent_and_transfer_policy() {
    let f = Fixture::new();
    let branch = git(&f.root, &["rev-parse", "HEAD"]);
    for prefix in [&["agent", "probe"][..], &["wt", "agent", "probe"]] {
        for (mods, label, dirty) in [
            (&["+child"][..], "create-child-auto", true),
            (
                &["+wt=fix", "--child", "--no-stash"][..],
                "create-child-named",
                false,
            ),
        ] {
            let args = [prefix, mods, &["--dry-run", "--json"]].concat();
            let plan: Value = serde_json::from_str(&ok(f.invoke(&f.root, &args, "false"))).unwrap();
            assert_eq!(plan["worktree_target"], label);
            assert_eq!(plan["target_dir"], Value::Null);
            assert_eq!(plan["source_kind"], "pending");
            assert_eq!(plan["transfer_dirty"], dirty);
            assert_eq!(
                plan["parent_worktree"],
                serde_json::json!({"id":"wt0","path":f.root,"branch":"main","oid":branch})
            );
            assert!(!f.root.join(".git/vwt").exists());
            assert!(!f.temp.path().join("launched").exists());
            assert_eq!(
                git(&f.root, &["branch", "--format=%(refname:short)"]),
                "main"
            );
        }
        let args = [prefix, &["+wt", "--dry-run", "--json"]].concat();
        let plan: Value = serde_json::from_str(&ok(f.invoke(&f.root, &args, "false"))).unwrap();
        assert_eq!(plan.get("parent_worktree"), Some(&Value::Null));
        assert_eq!(plan.get("transfer_dirty"), Some(&Value::Null));
    }
}
#[test]
fn wtf_agent_child_transfers_dirty_state_and_plain_remove_retains_inherited_dirt() {
    for prefix in [&["agent", "probe"][..], &["wt", "agent", "probe"]] {
        let f = Fixture::new();
        fs::write(f.root.join("tracked"), "staged").unwrap();
        git(&f.root, &["add", "tracked"]);
        fs::write(f.root.join("tracked"), "unstaged").unwrap();
        fs::write(f.root.join("extra"), "untracked").unwrap();
        let index = fs::read(f.root.join(".git/index")).unwrap();
        let args = [prefix, &["+child=topic", "+remove"]].concat();
        let out = f.invoke(&f.root, &args, ":");
        assert!(
            !out.status.success(),
            "expected refusal to remove dirty child"
        );
        assert_eq!(fs::read(f.root.join(".git/index")).unwrap(), index);
        let path = f.launched();
        assert_eq!(git(&path, &["show", ":tracked"]), "staged");
        assert_eq!(
            fs::read_to_string(path.join("tracked")).unwrap(),
            "unstaged"
        );
        assert_eq!(fs::read_to_string(path.join("extra")).unwrap(), "untracked");
        assert_eq!(
            f.family().nodes["wt1"].transfer_mode,
            TransferMode::DirtyCopy
        );
    }
}
#[test]
fn wtf_agent_child_no_stash_is_clean_and_merges_into_linked_parent() {
    let f = Fixture::new();
    let parent = f.linked();
    fs::write(parent.join("skip"), "local").unwrap();
    let main = git(&f.root, &["rev-parse", "HEAD"]);
    ok(f.invoke(&parent,&["agent","probe","+wt=topic","--child","+no-stash","+merge"],"test ! -e skip\ntest -z \"$(git status --porcelain)\"\ngit commit --allow-empty -qm contribution"));
    assert_eq!(git(&parent, &["log", "-1", "--format=%s"]), "contribution");
    assert_eq!(git(&f.root, &["rev-parse", "HEAD"]), main);
    assert!(!f.launched().exists());
    assert!(parent.join("skip").is_file());
}
#[test]
fn wtf_agent_child_lease_fails_closed_when_parent_reparented_or_detached() {
    for strategy in ["+ask", "+merge", "+merge/force"] {
        for action in [
            "git -C \"$PARENT\" checkout -q --detach",
            "git -C \"$ROOT\" worktree remove \"$PARENT\"",
            "\"$VIBE\" wt family reparent branch:parent --onto branch:other",
        ] {
            let f = Fixture::new();
            let parent = f.linked();
            git(
                &f.root,
                &[
                    "worktree",
                    "add",
                    "-qb",
                    "other",
                    f.temp.path().join("other").to_str().unwrap(),
                ],
            );
            let base = git(&f.root, &["rev-parse", "HEAD"]);
            let out = f.invoke(
                &parent,
                &[
                    "wt",
                    "agent",
                    "probe",
                    "+child=topic",
                    "--no-stash",
                    strategy,
                ],
                &format!("git commit --allow-empty -qm contribution\n{action}"),
            );
            assert!(
                String::from_utf8_lossy(&out.stderr).contains("Worktree retained:"),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            ok(out);
            assert_eq!(git(&f.root, &["rev-parse", "main"]), base);
            assert_eq!(git(&f.root, &["rev-parse", "parent"]), base);
            assert_eq!(git(&f.root, &["rev-parse", "other"]), base);
            assert_eq!(
                git(&f.launched(), &["log", "-1", "--format=%s"]),
                "contribution"
            );
        }
    }
}
#[test]
fn wtf_post_exit_retains_grandchildren_and_removes_clean_leaf() {
    for strategy in ["+remove/force", "+merge/force"] {
        let f = Fixture::new();
        let out = f.invoke(
            &f.root,
            &["agent", "probe", "+child=topic", strategy],
            "\"$VIBE\" wt switch --child --no-stash grand",
        );
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("living children"),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        ok(out);
        let nodes = f.family();
        assert!(f.launched().is_dir());
        assert!(Path::new(&nodes.nodes["wt2"].path).is_dir());
        assert_eq!(nodes.nodes["wt2"].parent_id.as_deref(), Some("wt1"));
    }
    let f = Fixture::new();
    fs::write(f.root.join("dirty"), "local").unwrap();
    ok(f.invoke(
        &f.root,
        &["agent", "probe", "+child=leaf", "--no-stash", "+remove"],
        ":",
    ));
    assert!(!f.launched().exists());
    assert!(f.root.join("dirty").exists());
}
#[test]
fn wtf_host_hydration_error_leaves_partial_without_launching() {
    let f = Fixture::new();
    fs::write(f.root.join("vibe.toml"), "[invalid").unwrap();
    let out = f.invoke(&f.root, &["agent", "probe", "+child=topic"], ":");
    assert!(!out.status.success());
    assert!(!f.temp.path().join("launched").exists());
    let family = f.family();
    assert_eq!(family.nodes.len(), 1);
    let pending = family.pending;
    assert_eq!(pending.len(), 1);
    assert_eq!(
        pending.values().next().unwrap().phase,
        PendingPhase::Partial
    );
}
