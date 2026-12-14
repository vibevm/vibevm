//! Wave 1 designer tail follow-ups: adopt undo wording, 120-col warning, Vibe-project autoclean.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use std::{fs, process::Command};

#[test]
fn p2b3_step0_adopt_undo_list_wording_red_baseline() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    let root = home.join("acme");
    fs::create_dir(&root).unwrap();
    for args in [
        vec!["init", "-qb", "main"],
        vec!["config", "user.name", "T"],
        vec!["config", "user.email", "t@e.invalid"],
        vec!["commit", "--allow-empty", "-qm", "init"],
        vec!["branch", "ext/orphan"],
    ] {
        assert!(
            Command::new("git")
                .current_dir(&root)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    let vibe = env!("CARGO_BIN_EXE_vibe");
    let adopt = Command::new(vibe)
        .current_dir(&root)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join("xdg"))
        .env_remove("ORCA_TERMINAL_HANDLE")
        .args(["--offline", "wt", "branch", "adopt", "ext/orphan", "main"])
        .output()
        .unwrap();
    assert!(adopt.status.success(), "{adopt:?}");
    let list = Command::new(vibe)
        .current_dir(&root)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join("xdg"))
        .env_remove("ORCA_TERMINAL_HANDLE")
        .args(["--offline", "wt", "undo", "--list"])
        .output()
        .unwrap();
    assert!(list.status.success(), "{list:?}");
    let stdout = String::from_utf8_lossy(&list.stdout);
    assert!(
        stdout.contains("adopted branch ext/orphan, parent main"),
        "expected aligned adopt journal summary, got:\n{stdout}"
    );
}

use std::{
    path::{Path, PathBuf},
    process::{Output, Stdio},
};
fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}
fn ok(out: Output) -> Output {
    assert!(out.status.success(), "{out:?}");
    out
}
struct Fixture {
    _tmp: tempfile::TempDir,
    home: PathBuf,
    root: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().canonicalize().unwrap();
        let root = home.join("acme");
        fs::create_dir(&root).unwrap();
        fs::create_dir(home.join("settings")).unwrap();
        git(&root, &["init", "-qb", "main"]);
        git(&root, &["config", "user.name", "T"]);
        git(&root, &["config", "user.email", "t@e.invalid"]);
        git(&root, &["commit", "--allow-empty", "-qm", "init"]);
        Self {
            _tmp: tmp,
            home,
            root,
        }
    }
    fn cmd(&self, root: &Path) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_vibe"));
        c.current_dir(root)
            .env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join("xdg"))
            .env("VIBE_SETTINGS", self.home.join("settings"))
            .env("VWT_CONFIG_PATH", self.home.join("absent"))
            .env_remove("ORCA_TERMINAL_HANDLE")
            .env_remove("VWT_LEASE_OWNERS")
            .stdin(Stdio::null());
        c
    }
    fn run(&self, root: &Path, args: &[&str]) -> Output {
        ok(self.cmd(root).args(args).output().unwrap())
    }
    fn counts(&self, changed: u64) {
        let out = self.run(&self.root, &["--offline", "wt", "status", "--json"]);
        let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let summary = &value["agent_fanout"];
        assert_eq!(summary["unchanged_removed"], 1, "{summary}");
        assert_eq!(summary["changed"], changed, "{summary}");
        assert_eq!(summary["running"], 0, "{summary}");
    }
}
#[test]
fn p2b3_switch_here_resource_warning_fits_within_120_columns() {
    let f = Fixture::new();
    fs::write(
        f.root.join(".vwt.toml"),
        "[[resource]]\nname=\"postgres\"\nup=\"true\"\ndown=\"true\"\n",
    )
    .unwrap();
    git(&f.root, &["add", ".vwt.toml"]);
    git(&f.root, &["commit", "-qm", "resources"]);
    let billing = f.home.join("billing");
    f.run(
        &f.root,
        &[
            "--offline",
            "wt",
            "--yes",
            "switch",
            "-c",
            "feat/billing",
            "--path",
            billing.to_str().unwrap(),
            "--no-cd",
        ],
    );
    f.run(
        &f.root,
        &["--offline", "wt", "branch", "create", "hotfix/pay"],
    );
    let out = f.run(
        &billing,
        &["--offline", "wt", "switch", "hotfix/pay", "--here"],
    );
    let stderr = String::from_utf8(out.stderr).unwrap();
    let lines: Vec<_> = stderr.lines().collect();
    assert_eq!(lines.len(), 2, "{stderr}");
    assert!(
        lines[0]
            .starts_with("Warning: slot 1 resources (postgres) remained in `feat/billing` state"),
        "{stderr}"
    );
    assert!(lines[0].chars().count() <= 120, "{stderr}");
    assert_eq!(lines[1], "  recreate with: vibe wt resources recreate wt1");
}
#[cfg(unix)]
#[test]
fn p2b3_vibe_agent_autocleans_unchanged_worktree_in_initialized_vibe_project() {
    let f = Fixture::new();
    f.run(&f.root, &["--offline", "init", "--no-sdd-flow"]);
    assert!(f.root.join("vibe.toml").is_file());
    assert!(f.root.join("vibevm/vibespecs/boot").is_dir());
    git(&f.root, &["add", "."]);
    git(&f.root, &["commit", "-qm", "initialize project"]);
    let script = f.home.join("probe.sh");
    fs::write(&script, "exit 0\n").unwrap();
    fs::write(
        f.home.join("settings/agents.toml"),
        format!(
            "[launchers.probe]\nkind=\"claude\"\ncommand=[\"sh\",{}]\n",
            serde_json::to_string(&script).unwrap()
        ),
    )
    .unwrap();
    let out = f.run(&f.root, &["agent", "probe", "+wt=run-clean"]);
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        !stderr.contains("without this project's boot lane"),
        "{stderr}"
    );
    assert!(
        stderr.contains("Auto-cleaned unchanged agent worktree"),
        "{stderr}"
    );
    assert!(!f.home.join("acme.run-clean").exists());
    f.counts(0);
    fs::write(&script, "printf changed > agent-output.txt\n").unwrap();
    f.run(&f.root, &["agent", "probe", "+wt=run-dirty"]);
    assert!(f.home.join("acme.run-dirty/agent-output.txt").is_file());
    f.counts(1);
    f.run(&f.root, &["agent", "probe", "+wt=run-dry", "--dry-run"]);
    assert!(!f.home.join("acme.run-dry").exists());
    f.counts(1);
}
