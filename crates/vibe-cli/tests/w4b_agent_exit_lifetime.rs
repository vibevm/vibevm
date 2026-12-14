#![deny(unsafe_code)]
use std::{fs, process::Command};

#[test]
fn step0_red_vibe_agent_child_records_agent_exit_lifetime_and_choice() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    let repo = home.join("repo");
    let settings = home.join("settings");
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(&settings).unwrap();
    for args in [
        &["init", "-qb", "main"][..],
        &["config", "user.name", "T"][..],
        &["config", "user.email", "t@e.st"][..],
        &["commit", "--allow-empty", "-qm", "base"][..],
    ] {
        assert!(
            Command::new("git")
                .current_dir(&repo)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    fs::write(
        settings.join("agents.toml"),
        "[launchers.probe]\nkind='claude'\ncommand=['sh','-c','exit 0']\n",
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .current_dir(&repo)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("XDG_CONFIG_HOME", home.join("xdg"))
        .env("VIBE_SETTINGS", &settings)
        .args(["agent", "probe", "+child=agent-lt", "+keep"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stdout={}\nstderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let raw = fs::read_to_string(repo.join(".git/vwt/lifetimes.json")).unwrap();
    assert!(
        raw.contains("\"AgentExit\"") && raw.contains("\"agent_choice_recorded\":true"),
        "expected AgentExit + agent_choice_recorded=true, got: {raw}"
    );
}

#[cfg(unix)]
use std::{
    path::{Path, PathBuf},
    process::{Child, Stdio},
    time::{Duration, Instant},
};
#[cfg(unix)]
use vibe_wt::{
    RepoContext, WtEnv,
    lifetime::{LifetimeEvalStatus::*, LifetimePolicy::*, *},
    ops_remove::{PruneOptions, run_prune},
};

#[cfg(unix)]
struct ChildGuard {
    supervisor: Child,
    home: PathBuf,
}
#[cfg(unix)]
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.supervisor.kill();
        let _ = self.supervisor.wait();
        let _ = fs::write(self.home.join("cleanup_release"), "");
        if !self.home.join("exited").exists()
            && let Ok(pid) = fs::read_to_string(self.home.join("probe_pid"))
            && let Ok(pid) = pid.trim().parse::<u32>()
            && pid > 1
        {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
        }
    }
}
#[cfg(unix)]
impl ChildGuard {
    fn wait_for(&mut self, file: &str) {
        let start = Instant::now();
        while !self.home.join(file).is_file() {
            assert!(
                start.elapsed() < Duration::from_secs(10)
                    && (file == "exited" || self.supervisor.try_wait().unwrap().is_none()),
                "missing {file}: {}",
                self.stderr()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    fn stderr(&self) -> String {
        fs::read_to_string(self.home.join("stderr")).unwrap()
    }
    fn finish(&mut self) -> i32 {
        let start = Instant::now();
        loop {
            if let Some(status) = self.supervisor.try_wait().unwrap() {
                return status.code().unwrap();
            }
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "supervisor timeout: {}",
                self.stderr()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
#[cfg(unix)]
fn git(path: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(path)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}

#[cfg(unix)]
#[test]
fn agent_exit_lifetime_active_keep_explicit_ask_cleanup_seam_replacement_and_sigkill() {
    for (name, flags) in [
        ("keep", &["+keep"][..]),
        ("seam-merge", &["+merge"]),
        ("seam-rm", &["+remove"]),
        ("borrower", &["+merge"]),
        ("living", &["+merge"]),
        ("dirty", &["+remove"]),
        ("existing", &["+keep"]),
        ("replace", &["+merge"]),
        ("default", &[]),
        ("ask", &["+ask"]),
        ("longask", &["--on-exit", "ask"]),
        ("failed", &[]),
        ("killed", &[]),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().canonicalize().unwrap();
        let root = home.join("repo");
        let settings = home.join("settings");
        fs::create_dir(&root).unwrap();
        fs::create_dir(&settings).unwrap();
        git(&root, &["init", "-qb", "main"]);
        git(&root, &["config", "user.name", "T"]);
        git(&root, &["config", "user.email", "t@e.st"]);
        let script = home.join("probe.sh");
        fs::write(
            &script,
            r#"set -eu
printf '%s' $$ > "$HOME/probe_pid"
touch "$READY_FILE"
while ! test -f "$RELEASE_FILE"; do sleep 0.02; done
if test "$CASE" = living; then "$VIBE_BIN" wt switch --child grandchild --no-cd; fi
touch "$EXITED_FILE"
if test "$CASE" = failed; then exit 7; fi
exit 0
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
        let mut cfg = String::from("[[hydrate]]\npath='shared'\nmode='symlink'\n");
        if name.starts_with("seam-") {
            cfg.push_str("[hooks]\n");
            for phase in ["pre_merge", "pre_remove"] {
                let hook = format!(
                    "touch '{0}/{phase}_ready'; i=0; while ! test -f '{0}/cleanup_release'; do i=$((i+1)); test $i -lt 600 || exit 1; sleep 0.02; done",
                    home.display()
                );
                cfg.push_str(&format!(
                    "{phase}=[{}]\n",
                    serde_json::to_string(&hook).unwrap()
                ));
            }
        }
        fs::write(root.join(".vwt.toml"), cfg).unwrap();
        fs::write(root.join(".gitignore"), "shared\n").unwrap();
        git(&root, &["add", "."]);
        git(&root, &["commit", "-qm", "base"]);
        let repo = RepoContext::discover(&root).unwrap();
        let common = &repo.git_common_dir;
        let path = home.join(format!("repo.{name}"));
        let vibe = || {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_vibe"));
            cmd.current_dir(&root)
                .env("HOME", &home)
                .env("USERPROFILE", &home)
                .env("XDG_CONFIG_HOME", home.join("config"))
                .env("VIBE_SETTINGS", &settings)
                .env("VWT_CONFIG_PATH", home.join("missing.toml"))
                .env("VIBE_BIN", env!("CARGO_BIN_EXE_vibe"))
                .env("CASE", name)
                .env("READY_FILE", home.join("ready"))
                .env("RELEASE_FILE", home.join("release"))
                .env("EXITED_FILE", home.join("exited"))
                .stdin(Stdio::null());
            cmd
        };
        if name.starts_with("seam-") {
            let out = vibe()
                .args(["wt", "--yes", "hooks", "approve"])
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
        }
        let mut cmd = vibe();
        cmd.args(["agent", "probe"]);
        if name == "existing" {
            git(
                &root,
                &["worktree", "add", "-qb", name, path.to_str().unwrap()],
            );
            set_worktree_lifetime(common, &path, Manual, 1).unwrap();
            cmd.args(["--worktree", name]);
        } else if name == "keep" {
            cmd.arg("+wt=keep");
        } else {
            cmd.arg(format!("+child={name}"));
        }
        let supervisor = cmd
            .args(flags)
            .stderr(fs::File::create(home.join("stderr")).unwrap())
            .spawn()
            .unwrap();
        let mut guard = ChildGuard {
            supervisor,
            home: home.clone(),
        };
        guard.wait_for("ready");
        let record = || {
            get_worktree_lifetime_readonly(common, &path)
                .unwrap()
                .unwrap()
        };
        let eval = || {
            let wt = repo
                .list_worktrees()
                .unwrap()
                .into_iter()
                .find(|w| w.path == path)
                .unwrap();
            evaluate_worktree_lifetime(&repo, &WtEnv::empty(), &wt, "main", 1).unwrap()
        };
        let retained = || {
            assert!(record().agent_choice_recorded, "{name}");
            assert!(
                matches!(eval(),Active{policy:AgentExit,summary} if summary.contains("retained by exit choice")),
                "{name}"
            );
        };
        if name != "existing" {
            assert!(!record().agent_choice_recorded);
            assert!(
                matches!(
                    eval(),
                    Active {
                        policy: AgentExit,
                        ..
                    }
                ),
                "{name}"
            );
        }
        match name {
            "keep" => {
                let report = run_prune(
                    &root,
                    &WtEnv::empty(),
                    &PruneOptions {
                        min_age_secs: 0,
                        dry_run: true,
                        ..Default::default()
                    },
                )
                .unwrap();
                assert!(
                    report
                        .skipped
                        .iter()
                        .any(|s| s.worktree_path == path && s.reason.contains("leased by agent")),
                    "{report:?}"
                );
            }
            "borrower" => {
                let external = home.join("external");
                git(
                    &root,
                    &[
                        "worktree",
                        "add",
                        "-qb",
                        "external",
                        external.to_str().unwrap(),
                    ],
                );
                fs::write(path.join("shared"), "data").unwrap();
                std::os::unix::fs::symlink(path.join("shared"), external.join("shared")).unwrap();
            }
            "dirty" => fs::write(path.join("untracked"), "retain").unwrap(),
            "replace" => {
                let old = home.join("old");
                fs::rename(&path, &old).unwrap();
                fs::create_dir(&path).unwrap();
                fs::copy(old.join(".git"), path.join(".git")).unwrap();
                set_worktree_lifetime(common, &path, Manual, 1).unwrap();
            }
            "killed" => {
                guard.supervisor.kill().unwrap();
                guard.supervisor.wait().unwrap();
            }
            _ => {}
        }
        fs::write(home.join("release"), "").unwrap();
        guard.wait_for("exited");
        if name.starts_with("seam-") {
            guard.wait_for(if name == "seam-merge" {
                "pre_merge_ready"
            } else {
                "pre_remove_ready"
            });
            retained();
            fs::write(home.join("cleanup_release"), "").unwrap();
        }
        if name != "killed" {
            let code = guard.finish();
            let err = guard.stderr();
            match name {
                "borrower" => {
                    assert!(code != 0 && err.contains("symlink"), "{err}");
                    assert!(path.is_dir());
                    retained();
                    continue;
                }
                "dirty" => {
                    assert_ne!(code, 0, "{err}");
                    assert!(path.join("untracked").exists());
                    retained();
                    continue;
                }
                "failed" => assert_eq!(code, 7, "{err}"),
                _ => assert_eq!(code, 0, "{name}: {err}"),
            }
            match name {
                "seam-merge" | "seam-rm" => continue,
                "keep" => {
                    retained();
                    continue;
                }
                "living" => assert!(err.contains("worktree has living children"), "{err}"),
                "replace" | "existing" => {
                    if name == "replace" {
                        assert!(err.contains("directory identity changed"), "{err}");
                    }
                    let r = record();
                    assert_eq!(r.policy, Manual);
                    assert_eq!(r.updated_at_epoch_secs, 1);
                    assert!(!r.agent_choice_recorded);
                    continue;
                }
                _ => {}
            }
        }
        assert!(!record().agent_choice_recorded, "{name}");
        assert!(
            matches!(eval(),Expired{policy:AgentExit,reason} if reason=="agent exited without an exit choice"),
            "{name}"
        );
    }
}
