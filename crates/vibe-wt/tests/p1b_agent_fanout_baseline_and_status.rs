use vibe_wt::ops_inspect::StatusReport;

#[test]
fn p1b_step0_status_report_exposes_agent_fanout_summary() {
    let report = StatusReport::default();
    assert!(report.agent_fanout.is_none());
}

specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_wt::{RepoContext, SwitchOptions, WtEnv, ops_inspect::*, run_switch};
fn git(path: &Path, args: &[&str]) -> Vec<u8> {
    let o = Command::new("git")
        .current_dir(path)
        .args(args)
        .output()
        .unwrap();
    assert!(o.status.success(), "{args:?}: {o:?}");
    o.stdout
}
struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    child: PathBuf,
    repo: RepoContext,
    env: WtEnv,
    id: String,
}
impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap().join("repo");
        fs::create_dir(&root).unwrap();
        for args in [
            vec!["init", "-qb", "main"],
            vec!["config", "user.name", "T"],
            vec!["config", "user.email", "t@example.invalid"],
        ] {
            git(&root, &args);
        }
        fs::write(
            root.join(".gitignore"),
            "target/\nnode_modules/\nexplicit/\nowned.ignored\n.env.vwt\n",
        )
        .unwrap();
        fs::write(root.join(".vwt.toml"), "[[hydrate]]\npath='explicit'\ncache=true\n[[hydrate]]\npath='links/deep'\nmode='symlink'\n").unwrap();
        fs::write(root.join("tracked"), "base").unwrap();
        git(&root, &["add", "."]);
        git(&root, &["commit", "-qm", "base"]);
        let env = WtEnv::empty();
        let r = run_switch(
            &root,
            &env,
            &SwitchOptions {
                target: "child".into(),
                child: true,
                create: true,
                no_cd: true,
                ..Default::default()
            },
        )
        .unwrap();
        let child = r.target_path;
        for name in ["target", "node_modules", "explicit", "local_tagged_dir"] {
            fs::create_dir_all(child.join(name)).unwrap();
            fs::write(child.join(name).join("file"), "old").unwrap();
        }
        for name in ["target", "local_tagged_dir"] {
            fs::write(
                child.join(name).join("CACHEDIR.TAG"),
                vibe_wt::ops_trash::CACHEDIR_TAG_SIGNATURE,
            )
            .unwrap();
        }
        let repo = RepoContext::discover(&root).unwrap();
        Self {
            _dir: dir,
            root,
            child,
            repo,
            env,
            id: r.family_id.unwrap(),
        }
    }
    fn capture(&self) -> AgentLaunchBaseline {
        capture_agent_launch_baseline(&self.repo, &self.env, "run", true, &self.child, "child")
            .unwrap()
    }
    fn verdict(&self, b: &AgentLaunchBaseline) -> UnchangedVerdict {
        evaluate_unchanged_for_autoclean(&self.repo, &self.env, b, Some(&self.id)).unwrap()
    }
}
#[test]
fn p1b_baseline_excludes_confirmed_caches_while_catching_tracked_env_vwt_protected_files_inside_cache_roots_unignored_cachedir_tag_staged_untracked_shelves_children_and_borrowers()
 {
    for case in [
        "cache",
        "tracked",
        "env",
        "protected",
        "tag-edit",
        "tag-add",
        "staged",
        "untracked",
        "ignored",
        "commit",
        "shelf",
        "child",
        "borrower",
        "cache-tracked",
    ] {
        let f = Fixture::new();
        if case == "env" || case == "cache-tracked" {
            let path = if case == "env" {
                ".env.vwt"
            } else {
                "target/file"
            };
            git(&f.child, &["add", "-f", path]);
            git(&f.child, &["commit", "-qm", "tracked special file"]);
        }
        let b = f.capture();
        assert_eq!(f.verdict(&b), UnchangedVerdict::Unchanged, "{case}");
        match case {
            "cache" => {
                for dir in ["target", "node_modules", "explicit"] {
                    fs::write(f.child.join(dir).join("file"), "new").unwrap();
                    fs::write(f.child.join(dir).join("new"), "new").unwrap();
                }
            }
            "tracked" => fs::write(f.child.join("tracked"), "changed").unwrap(),
            "env" => fs::write(f.child.join(".env.vwt"), "changed").unwrap(),
            "cache-tracked" => fs::write(f.child.join("target/file"), "changed").unwrap(),
            "protected" => fs::write(f.child.join("target/.env.secret"), "private").unwrap(),
            "tag-edit" => fs::write(f.child.join("local_tagged_dir/file"), "changed").unwrap(),
            "tag-add" => fs::write(f.child.join("local_tagged_dir/new"), "new").unwrap(),
            "staged" => {
                fs::write(f.child.join("tracked"), "index").unwrap();
                git(&f.child, &["add", "tracked"]);
                fs::write(f.child.join("tracked"), "base").unwrap();
            }
            "untracked" => fs::write(f.child.join("new"), "new").unwrap(),
            "ignored" => fs::write(f.child.join("owned.ignored"), "new").unwrap(),
            "commit" => {
                git(&f.child, &["commit", "--allow-empty", "-qm", "new"]);
            }
            "shelf" => {
                fs::write(f.child.join("tracked"), "shelved").unwrap();
                vibe_wt::shelf::ShelfStore::new(&f.repo.git_common_dir)
                    .shelve_worktree(&f.repo, &f.child, "child", Some(&f.id), true)
                    .unwrap()
                    .unwrap();
            }
            "child" => {
                run_switch(
                    &f.child,
                    &f.env,
                    &SwitchOptions {
                        target: "grandchild".into(),
                        child: true,
                        create: true,
                        no_cd: true,
                        ..Default::default()
                    },
                )
                .unwrap();
            }
            "borrower" => {
                #[cfg(unix)]
                {
                    fs::create_dir_all(f.root.join("links")).unwrap();
                    std::os::unix::fs::symlink(&f.child, f.root.join("links/deep")).unwrap();
                }
                #[cfg(not(unix))]
                {
                    continue;
                }
            }
            _ => unreachable!(),
        }
        let v = f.verdict(&b);
        if case == "cache" {
            assert_eq!(v, UnchangedVerdict::Unchanged);
        } else {
            assert!(
                matches!(v, UnchangedVerdict::Changed { .. }),
                "{case}: {v:?}"
            );
        }
    }
}
fn find_payload(root: &Path, name: &str) -> Vec<PathBuf> {
    let mut result = vec![];
    let mut stack = vec![root.to_owned()];
    while let Some(p) = stack.pop() {
        if let Ok(entries) = fs::read_dir(p) {
            for e in entries {
                let p = e.unwrap().path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.file_name().unwrap() == name {
                    result.push(p);
                }
            }
        }
    }
    result
}
#[test]
fn p1b_hydrated_untracked_non_ignored_secret_autocleans_into_trash_without_leaking_to_git_objects_and_retains_on_mutation()
 {
    for mutate in [false, true] {
        let f = Fixture::new();
        let secret = "TOP_SECRET_HYDRATED_TOKEN_P1B_991";
        fs::write(f.child.join(".env.hydrated"), secret).unwrap();
        let b = f.capture();
        if mutate {
            fs::write(f.child.join(".env.hydrated"), "MUTATED_SECRET_P1B_992").unwrap();
        }
        let mut active = vibe_wt::lease::acquire_agent_lease(
            &f.repo.git_common_dir,
            &f.child,
            Some("child"),
            "probe",
        )
        .unwrap();
        let held = active
            .try_handoff_to_mutation_guard(&f.repo.git_common_dir)
            .unwrap();
        let result =
            run_remove_unchanged_autoclean(&f.repo, &f.env, &held, &b, Some(&f.id), true, None)
                .unwrap();
        let payload = find_payload(&f.repo.git_common_dir.join("vwt/trash"), ".env.hydrated");
        if mutate {
            assert!(matches!(
                result,
                AutocleanRemoveOutcome::RetainedChanged { .. }
            ));
            assert_eq!(
                fs::read_to_string(f.child.join(".env.hydrated")).unwrap(),
                "MUTATED_SECRET_P1B_992"
            );
            assert!(payload.is_empty());
        } else {
            assert!(
                matches!(result, AutocleanRemoveOutcome::Removed(_)),
                "{result:?}"
            );
            assert!(!f.child.exists());
            assert_eq!(payload.len(), 1);
            assert_eq!(fs::read_to_string(&payload[0]).unwrap(), secret);
        }
        let objects = git(
            &f.root,
            &[
                "cat-file",
                "--batch-check=%(objectname) %(objecttype)",
                "--batch-all-objects",
            ],
        );
        for row in String::from_utf8(objects).unwrap().lines() {
            let (oid, kind) = row.split_once(' ').unwrap();
            if kind == "blob" {
                assert!(
                    !git(&f.root, &["cat-file", "-p", oid])
                        .windows(secret.len())
                        .any(|b| b == secret.as_bytes())
                );
            }
        }
    }
}
