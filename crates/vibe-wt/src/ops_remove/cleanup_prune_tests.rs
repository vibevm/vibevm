#![deny(unsafe_code)]
use super::super::prune::{PruneOptions, run_prune};
use crate::{
    WtEnv,
    lifetime::{WorktreeOrigin, record_policy_with_origin},
};
use std::{fs, path::PathBuf};

struct Fixture {
    _tmp: tempfile::TempDir,
    main: PathBuf,
    topic: PathBuf,
    env: WtEnv,
}
impl Fixture {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        for cmd in [
            "init -qb main main",
            "-C main -c user.email=t@example.org -c user.name=T commit --allow-empty -qm initial",
            "-C main worktree add -qb topic ../topic",
        ] {
            assert!(
                std::process::Command::new("git")
                    .current_dir(tmp.path())
                    .args(cmd.split_whitespace())
                    .status()
                    .unwrap()
                    .success()
            );
        }
        let main = tmp.path().join("main");
        let topic = tmp.path().join("topic");
        crate::family::ensure_initialized(&main.join(".git")).unwrap();
        let mut env = WtEnv::empty();
        env.vibe_settings = Some(tmp.path().join("host"));
        fs::create_dir(env.vibe_settings.as_ref().unwrap()).unwrap();
        Self {
            _tmp: tmp,
            main,
            topic,
            env,
        }
    }
    fn run(&self, policy: &str, remove: bool) {
        fs::write(
            self.env
                .vibe_settings
                .as_ref()
                .unwrap()
                .join("settings.toml"),
            format!("[agents.cleanup]\n{policy}\n"),
        )
        .unwrap();
        let report = run_prune(
            &self.main,
            &self.env,
            &PruneOptions {
                min_age_secs: 0,
                foreground: true,
                yes: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            report
                .candidates
                .iter()
                .any(|c| c.branch == "topic" && c.removed),
            remove,
            "{:?}",
            report.skipped
        );
        assert_eq!(self.topic.exists(), !remove);
    }
}
#[test]
fn cleanup_prune_ignored_file_policy() {
    let f = Fixture::new();
    fs::write(f.main.join(".git/info/exclude"), "cache\n").unwrap();
    fs::write(f.topic.join("cache"), "local").unwrap();
    f.run("merged=true\nkeep_ignored_files=\"any-local-files\"", false);
    f.run("merged=true\nkeep_ignored_files=\"uncommitted\"", true);
}
#[test]
fn cleanup_prune_origin_rules() {
    use WorktreeOrigin::*;
    for (origin, key, other) in [
        (AutomationRun, "automation_runs", "bot_workspaces"),
        (BotWorkspace, "bot_workspaces", "orchestration_workers"),
        (
            OrchestrationWorker,
            "orchestration_workers",
            "automation_runs",
        ),
    ] {
        let f = Fixture::new();
        record_policy_with_origin(
            &f.main.join(".git"),
            &f.topic,
            &f.env,
            Some("merged"),
            None,
            Some(origin),
        )
        .unwrap();
        f.run(&format!("{other}=true"), false);
        f.run(&format!("{key}=true"), true);
    }
}
#[test]
fn cleanup_prune_checkout_replaces_host() {
    let f = Fixture::new();
    let decoy = f.main.join(".git/.vibe/settings.local.toml");
    fs::create_dir_all(decoy.parent().unwrap()).unwrap();
    fs::write(decoy, "[agents.repo]\nworkspace_cleanup_policy=\"off\"\n").unwrap();
    let local = f.main.join(".vibe/settings.local.toml");
    fs::create_dir_all(local.parent().unwrap()).unwrap();
    fs::write(&local, "[agents.repo]\nworkspace_cleanup_policy=\"off\"\n").unwrap();
    f.run("merged=true", false);
    fs::write(
        local,
        r#"[agents.repo.workspace_cleanup_policy]
merged=true
inactive={enabled=false,after_days=30}
unchanged={enabled=false,after_days=1}
automation_runs=false
bot_workspaces=false
orchestration_workers=false
keep_ignored_files="uncommitted"
"#,
    )
    .unwrap();
    f.run("merged=false", true);
}
