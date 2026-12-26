#![deny(unsafe_code)]
use std::{env, fs, path::Path, process::Command};
fn isolated(name: &str, run: impl FnOnce()) {
    if env::var("PREFS_EFFECT_CHILD").as_deref() == Ok(name) {
        run();
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let project = root.join("project");
    fs::create_dir(&project).unwrap();
    let out = Command::new(env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .current_dir(project)
        .env("PREFS_EFFECT_CHILD", name)
        .env("HOME", root)
        .env("USERPROFILE", root)
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("VIBE_SETTINGS", root.join("settings"))
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .env_remove("VIBE_AGENT_SESSION")
        .env_remove("VIBE_AGENT_TOKEN")
        .env_remove("VIBE_BOT_ID")
        .env_remove("VIBE_GITHUB_CLI_TIMEOUT")
        .env_remove("VIBE_GITHUB_CLI_TIMEOUT_MS")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .output()
        .unwrap();
    assert!(
        out.status.success() && String::from_utf8_lossy(&out.stdout).contains("1 passed"),
        "{out:?}"
    );
}

fn save(key: &str, value: &str) {
    let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .args(["prefs", "set", &format!("agents.{key}"), value])
        .output()
        .unwrap();
    assert!(out.status.success(), "{key}={value}: {out:?}");
}

fn resolved() -> toml::Table {
    let layer = |path| match fs::read_to_string(path) {
        Ok(text) => toml::from_str(&text).unwrap(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Default::default(),
        Err(e) => panic!("{e}"),
    };
    let raw = LayeredRaw {
        l1: layer(Path::new(&env::var_os("VIBE_SETTINGS").unwrap()).join("settings.toml")),
        l3: layer(".vibe/settings.local.toml".into()),
        ..Default::default()
    };
    AgentSettings::resolve(&raw).unwrap().values
}

use vibe_settings::{agents::AgentSettings, loader::LayeredRaw};
use vibe_wt::{
    WtEnv,
    forge::{
        auth,
        drafts::Model,
        preferences::{Composer, Destination, GitPreferences},
        workflow::State,
    },
    lifetime::cleanup::{Candidate, Member, Policy, evaluate_cleanup_plan},
    recipe::{
        catalog::{Catalog, Kind, Project},
        task,
    },
    repo_settings::{Settings, SyncAction},
};
fn prefs() -> GitPreferences {
    resolved()["git"].clone().try_into().unwrap()
}
#[test]
fn git_plans() {
    isolated("git_plans", || {
        let create = || {
            prefs()
                .create(Path::new("feature"), "pat", "fix", "main", false)
                .unwrap()
        };
        for enabled in [false, true] {
            let flag = &enabled.to_string();
            save("git.bypass_concurrency_queue", flag);
            // SET-GIT-BYPASS-CONCURRENCY-QUEUE
            assert_eq!(
                create()
                    .dispatch(|_, _| Ok(false), |_, _| Ok(true), |_| {})
                    .unwrap(),
                enabled
            );
            save(
                "git.branch_prefix_strategy",
                if enabled { "git-username" } else { "none" },
            );
            // SET-GIT-BRANCH-PREFIX-STRATEGY
            assert!(
                create()
                    .argv
                    .contains(&String::from(if enabled { "pat/fix" } else { "fix" }))
            );
            save("git.compare_against_upstream", flag);
            // SET-GIT-COMPARE-AGAINST-UPSTREAM
            assert_eq!(
                prefs().diff("main", Some("origin/main"))[1],
                if enabled { "origin/main" } else { "main" }
            );
            save("git.update_local_base_branch", flag);
            // SET-GIT-UPDATE-LOCAL-BASE-BRANCH
            assert_eq!(
                prefs()
                    .base_update("main", &"a".repeat(40), &"b".repeat(40), true, false)
                    .is_some(),
                enabled
            );
            save(
                "git.source_control_group_order",
                if enabled {
                    "staged-first"
                } else {
                    "changes-first"
                },
            );
            // SET-GIT-SOURCE-CONTROL-GROUP-ORDER
            assert_eq!(
                prefs().changes(&["a"], &["b"])[0],
                if enabled { "staged" } else { "changes" }
            );
            save(
                "git.source_control_view_mode",
                if enabled { "tree" } else { "list" },
            );
            // SET-GIT-SOURCE-CONTROL-VIEW-MODE
            assert_eq!(
                prefs().changes(&["src/a"], &[])[1],
                if enabled { "src/" } else { "src/a" }
            );
        }
        for ms in [22000, 44000] {
            save("git.github_cli_timeout", &ms.to_string());
            // SET-GIT-GITHUB-CLI-TIMEOUT
            assert_eq!(prefs().dispatch_cli("gh", &[], |_, _, d| d.as_millis()), ms);
        }
    });
}
#[test]
fn review_plans() {
    isolated("review_plans", || {
        let file = "pull_request_template.md";
        fs::write(file, "Checklist").unwrap();
        for enabled in [false, true] {
            let flag = &enabled.to_string();
            save("git.pr_default_draft", flag);
            save("git.pr_default_use_template", flag);
            let mut form = Composer::default();
            prefs().open(&mut form, true, Some((Path::new("."), file)), || None);
            // SET-GIT-PR-DEFAULT-DRAFT
            assert_eq!(form.draft, enabled);
            // SET-GIT-PR-DEFAULT-USE-TEMPLATE
            assert_eq!(form.body, if enabled { "Checklist" } else { "" });
            save("git.pr_default_open_after_create", flag);
            // SET-GIT-PR-DEFAULT-OPEN-AFTER-CREATE
            assert_eq!(
                prefs().after_submit(true),
                if enabled {
                    Destination::Review
                } else {
                    Destination::Stay
                }
            );
            save(
                "git.pr_auto_refresh",
                if enabled { "normal" } else { "off" },
            );
            // SET-GIT-PR-AUTO-REFRESH
            assert_eq!(
                prefs()
                    .next_poll(State::Ready, true, false, false)
                    .is_some(),
                enabled
            );
            save(
                "git.pr_bot_author_overrides",
                if enabled { r#"["helper"]"# } else { "[]" },
            );
            // SET-GIT-PR-BOT-AUTHOR-OVERRIDES
            assert_eq!(prefs().reviewers(&[("Helper", false)]).is_empty(), enabled);
        }
    });
}
#[test]
fn branch_recipes() {
    isolated("branch_recipes", || {
        let prepare = || {
            prefs()
                .prepare(
                    "branch",
                    &["codex"],
                    &[Model {
                        name: "local",
                        default: true,
                        runnable: true,
                        efforts: &[],
                    }],
                    0,
                    &[("name", "fix")],
                )
                .unwrap()
        };
        save("git.ai_actions_enabled", "true");
        save("git.auto_rename_branch_from_work", "true");
        for prefix in ["topic", "bug"] {
            save(
                "git.ai_action_recipes",
                &r#"{target="codex",model="local",prompts={branch="PREFIX/{{name}}"}}"#
                    .replace("PREFIX", prefix),
            );
            // SET-GIT-AI-ACTION-RECIPES
            assert_eq!(prepare().unwrap().prompt, format!("{prefix}/fix"));
        }
        for b in [false, true] {
            save("git.ai_actions_enabled", &b.to_string());
            // SET-GIT-AI-ACTIONS-ENABLED
            assert_eq!(prepare().is_some(), b);
        }
        for b in [false, true] {
            save("git.auto_rename_branch_from_work", &b.to_string());
            // SET-GIT-AUTO-RENAME-BRANCH-FROM-WORK
            assert_eq!(prepare().is_some(), b);
        }
    });
}
#[test]
fn checkout_plans() {
    isolated("checkout_plans", || {
        let root = env::current_dir().unwrap();
        let checkout = || Settings::for_checkout(&WtEnv::from_process(), &root).unwrap();
        for b in [false, true] {
            save(
                "general.external_worktrees",
                if b {
                    r#"{external="show"}"#
                } else {
                    r#"{external="hide"}"#
                },
            );
            // SET-GENERAL-EXTERNAL-WORKTREES
            assert_eq!(checkout().visible(&root, false), b);
            save("repo.fork_sync_mode", if b { "safe-auto" } else { "off" });
            // SET-REPO-FORK-SYNC-MODE
            assert_eq!(
                checkout().fork_sync(true, true),
                if b {
                    SyncAction::FastForwardOnly
                } else {
                    SyncAction::Skip
                }
            );
            save(
                "repo.agent_workspace_trust",
                if b { "pre-trust" } else { "agent-asks" },
            );
            // SET-REPO-AGENT-WORKSPACE-TRUST
            assert_eq!(checkout().launch(false, true, false, true).request_trust, b);
            save(
                "repo.hook_agent_startup_policy",
                if b {
                    "start-immediately"
                } else {
                    "wait-for-setup"
                },
            );
            // SET-REPO-HOOK-AGENT-STARTUP-POLICY
            assert_eq!(checkout().launch(true, true, false, true).ready, b);
            save(
                "repo.windows_project_runtime",
                if b {
                    r#"{mode="wsl",distro="Debian"}"#
                } else {
                    r#"{mode="windows-host"}"#
                },
            );
            // SET-REPO-WINDOWS-PROJECT-RUNTIME
            assert_eq!(
                checkout().windows_command(None, false, "git").unwrap()[0],
                if b { "wsl.exe" } else { "git" }
            );
        }
        for dir in ["cache", "out"] {
            save("repo.worktree_shared_paths", &format!("[{dir:?}]"));
            // SET-REPO-WORKTREE-SHARED-PATHS
            assert_eq!(
                checkout()
                    .shared_paths(&root, &root.join("copy"), false)
                    .unwrap()[0]
                    .target,
                root.join("copy").join(dir)
            );
        }
    });
}
#[test]
fn catalog() {
    isolated("catalog", || {
        for (name, code, icon, hidden) in [("First", "fo", "F", false), ("Next", "nx", "N", true)] {
            save(
                "repo.display_name_and_shortcode",
                &format!("{{name={name:?},shortcode={code:?}}}"),
            );
            save(
                "repo.icon_and_color",
                &format!("{{icon={icon:?},color=\"#123456\"}}"),
            );
            save("repo.hide_from_sidebar", &hidden.to_string());
            let mut catalog = Catalog::default();
            assert!(catalog.insert(Project::new(
                &env::current_dir().unwrap(),
                Kind::Git,
                "local"
            )));
            let row = &catalog.rows[0];
            // SET-REPO-DISPLAY-NAME-AND-SHORTCODE
            assert_eq!(row.shortcode.as_ref().unwrap(), &code.to_uppercase());
            assert_eq!(row.name, name);
            // SET-REPO-ICON-AND-COLOR
            assert_eq!(row.icon.as_deref(), Some(icon));
            // SET-REPO-HIDE-FROM-SIDEBAR
            assert_eq!(row.hidden, hidden);
        }
    });
}
#[test]
fn forge_identity() {
    isolated("forge_identity", || {
        let env = WtEnv::from_process();
        let project = auth::remote("https://github.com/group/project.git", &env).unwrap();
        let accounts = ["first", "second"].map(|name| auth::Account {
            host: "github.com".into(),
            name: name.into(),
            login: name.into(),
            method: auth::Method::Browser,
            scopes: vec![],
            available: true,
        });
        for name in ["first", "second"] {
            save(
                "repo.github_account",
                &format!("{{host=\"github.com\",repo=\"group/project\",sign_in={name:?}}}"),
            );
            // SET-REPO-GITHUB-ACCOUNT
            assert_eq!(
                project
                    .select("local", &auth::bindings(&env).unwrap(), &accounts)
                    .unwrap()
                    .account(),
                name
            );
        }
    });
}
#[test]
fn cleanup_targets() {
    isolated("cleanup_targets", || {
        let eligible = |kind| {
            let policy = Policy::from_settings(
                resolved()["cleanup"].as_table().unwrap(),
                Default::default(),
            )
            .unwrap();
            let c = Candidate {
                id: "local:test".into(),
                enclosing: None,
                siblings: vec![],
                members: vec![Member {
                    repo: "test".into(),
                    git_verified: true,
                    merged: false,
                    unchanged: false,
                    holds: Default::default(),
                }],
                created_ms: 1,
                active_ms: 1,
                automation: kind == 0,
                bot: kind == 1,
                worker: kind == 2,
            };
            evaluate_cleanup_plan(&[c], &policy, 86_400_000, true)[0]
                .decision
                .is_ok()
        };
        for b in [false, true] {
            let flag = &b.to_string();
            save("cleanup.automation_runs", flag);
            // SET-CLEANUP-AUTOMATION-RUNS
            assert_eq!(eligible(0), b);
            save("cleanup.bot_workspaces", flag);
            // SET-CLEANUP-BOT-WORKSPACES
            assert_eq!(eligible(1), b);
            save("cleanup.orchestration_workers", flag);
            // SET-CLEANUP-ORCHESTRATION-WORKERS
            assert_eq!(eligible(2), b);
        }
    });
}
fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap().trim().into()
}
#[test]
fn task_checkout() {
    isolated("task_checkout", || {
        let root = env::current_dir().unwrap();
        git(&root, &["init", "-b", "main"]);
        let commit = || {
            git(
                &root,
                &[
                    "-c",
                    "user.name=Fixture",
                    "-c",
                    "user.email=fixture@example.invalid",
                    "commit",
                    "--allow-empty",
                    "-m",
                    "test: fixture",
                ],
            );
            git(&root, &["rev-parse", "HEAD"])
        };
        let first = commit();
        git(&root, &["branch", "earlier"]);
        let second = commit();
        for (base, oid, member) in [("earlier", first, "alpha"), ("main", second, "beta")] {
            save("repo.initial_base_ref", base);
            save(
                "repo.project_members",
                &format!(
                    "[{{source={:?},relative={member:?}}}]",
                    root.to_str().unwrap()
                ),
            );
            let dest = root.parent().unwrap().join(member);
            let folder =
                task::materialize_project(&dest, member, &WtEnv::from_process(), &root).unwrap();
            // SET-REPO-PROJECT-MEMBERS
            assert_eq!(folder.members[0].path, dest.join(member));
            // SET-REPO-INITIAL-BASE-REF
            assert_eq!(git(&dest.join(member), &["rev-parse", "HEAD"]), oid);
        }
    });
}
#[test]
fn approval() {
    use vibe_wt::recipe::{
        WORKSPACE, digest,
        dispatch::{Failure, ScriptPlan, Selection},
    };
    isolated("approval", || {
        let root = env::current_dir().unwrap();
        git(&root, &["init", "-b", "main"]);
        let file = root.join(WORKSPACE);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(
            file,
            "workspace_version=1\n[lifecycle]\nsetup=[\"build\"]\n",
        )
        .unwrap();
        let key = digest(root.join(".git").to_str().unwrap().as_bytes());
        for script in ["other", "build"] {
            let hash = digest(script.as_bytes());
            save(
                "repo.hook_trust_approvals",
                &format!("{{{key}={{setup={{{hash}=123}}}}}}"),
            );
            let result = ScriptPlan::prepare(&root, &WtEnv::from_process(), Selection::Setup);
            // SET-REPO-HOOK-TRUST-APPROVALS
            if script == "build" {
                assert_eq!(result.ok().unwrap().scripts(), ["build"]);
            } else {
                assert!(matches!(result, Err(Failure::Trust(_))));
            }
        }
    });
}

#[test]
fn live_hook_approval() {
    use vibe_wt::{
        config::{ApprovalsStore, HooksConfig},
        hooks::{HookContext, HookPhase, HookPlan},
        recipe::digest,
    };
    isolated("live_hook_approval", || {
        let root = env::current_dir().unwrap();
        git(&root, &["init", "-b", "main"]);
        let repo = root.join(".git");
        let key = repo.to_str().unwrap();
        let id = digest(key.as_bytes());
        let cmd = "echo approved > marker";
        let mut hooks = HooksConfig::default();
        hooks.pre_merge.push(cmd.into());
        hooks.post_init.push(cmd.into());
        let ctx = HookContext {
            repo: "project".into(),
            repo_root: root.clone(),
            worktree_path: root.clone(),
            branch: "main".into(),
            target_branch: None,
            slot: None,
            port_offset: None,
        };
        for script in ["other", cmd] {
            let hash = digest(script.as_bytes());
            save(
                "repo.hook_trust_approvals",
                &format!("{{{id}={{pre_merge={{{hash}=123}}}}}}"),
            );
            let store =
                ApprovalsStore::load(&WtEnv::from_process().approvals_path().unwrap()).unwrap();
            let approve =
                |phase| HookPlan::from_hooks(key, &hooks, &[phase]).approve(&store, false, false);
            assert!(approve(HookPhase::PostInit).is_err());
            let plan = approve(HookPhase::PreMerge);
            if script == cmd {
                plan.unwrap().run_phase(HookPhase::PreMerge, &ctx).unwrap();
            } else {
                assert!(plan.is_err());
            }
            assert_eq!(root.join("marker").exists(), script == cmd);
        }
    });
}
