#![deny(unsafe_code)]
use std::{path::Path, time::Duration};
use vibe_wt::{
    forge::{preferences::*, workflow::State},
    lifetime::cleanup::*,
};
fn git(raw: &str) -> GitPreferences {
    toml::from_str(raw).unwrap()
}
fn create(raw: &str) -> CreatePlan {
    git(raw)
        .create(Path::new("checkout"), "sam", "feature", "main", false)
        .unwrap()
}
fn run(raw: &str) -> (bool, Duration, bool) {
    let mut packed = false;
    let (queued, d) = create(raw)
        .dispatch(
            |_, d| Ok((true, d)),
            |_, d| Ok((false, d)),
            |args| packed = args[0] == "pack-refs",
        )
        .unwrap();
    (queued, d, packed)
}
fn recipe(raw: &str, kind: &str) -> Option<String> {
    git(&format!("{raw}\n[ai_action_recipes]\ntarget='local'\nmodel='m'\nprompts.branch='rename'\nprompts.commit='commit'" )).prepare(kind,&["local"],&[],25,&[]).unwrap().map(|r|r.prompt)
}
fn compose(raw: &str) -> Composer {
    let mut f = Composer::default();
    git(raw).open(&mut f, true, None, || {
        Some(("title".into(), "generated".into()))
    });
    f
}

#[test]
// effect-witness: SET-GIT-BRANCH-PREFIX-STRATEGY
fn git_branch_prefix_strategy() {
    assert!(
        create("branch_prefix_strategy='git-username'")
            .argv
            .contains(&"sam/feature".into())
    );
    assert!(
        create("branch_prefix_strategy='none'")
            .argv
            .contains(&"feature".into())
    );
}

#[test]
// effect-witness: SET-GIT-BRANCH-PREFIX-CUSTOM
fn git_branch_prefix_custom() {
    assert!(
        create("branch-prefix='/team//one/'")
            .argv
            .contains(&"team/one/feature".into())
    );
    assert!(
        create("branch-prefix='two'")
            .argv
            .contains(&"two/feature".into())
    );
}

#[test]
// effect-witness: SET-GIT-AUTO-RENAME-BRANCH-FROM-WORK
fn git_auto_rename_branch_from_work() {
    let f = |v| {
        recipe(
            &format!("ai_actions_enabled=true\nauto_rename_branch_from_work={v}"),
            "branch",
        )
    };
    assert_eq!(f(false), None);
    assert_eq!(f(true).as_deref(), Some("rename"));
}

#[test]
// effect-witness: SET-GIT-AI-ACTIONS-ENABLED
fn git_ai_actions_enabled() {
    assert_eq!(recipe("ai_actions_enabled=false", "commit"), None);
    assert_eq!(
        recipe("ai_actions_enabled=true", "commit").as_deref(),
        Some("commit")
    );
}

#[test]
// effect-witness: SET-GIT-AI-ACTION-RECIPES
fn git_ai_action_recipes() {
    let f = |prompt: &str| {
        git(&format!("ai_actions_enabled=true\n[ai_action_recipes]\ntarget='local'\nmodel='m'\nprompts.commit='{prompt}'")).prepare("commit",&["local"],&[],25,&[("file","a")]).unwrap().unwrap().prompt
    };
    assert_eq!(f("check {{file}}"), "check a");
    assert_eq!(f("fix {{file}}"), "fix a");
}

#[test]
// effect-witness: SET-GIT-COMPARE-AGAINST-UPSTREAM
fn git_compare_against_upstream() {
    let f = |v| git(&format!("compare_against_upstream={v}")).diff("main", Some("origin/topic"))[1];
    assert_eq!(f(false), "main");
    assert_eq!(f(true), "origin/topic");
}

#[test]
// effect-witness: SET-GIT-UPDATE-LOCAL-BASE-BRANCH
fn git_update_local_base_branch() {
    let f = |v, checked| {
        git(&format!("update_local_base_branch={v}")).base_update(
            "main",
            &"a".repeat(40),
            &"b".repeat(40),
            true,
            checked,
        )
    };
    assert!(f(false, false).is_none());
    assert_eq!(f(true, false).unwrap()[1], "refs/heads/main");
    assert!(f(true, true).is_none());
}

#[test]
// effect-witness: SET-GIT-PR-DEFAULT-DRAFT
fn git_pr_default_draft() {
    assert!(!compose("pr_default_draft=false").draft);
    assert!(compose("pr_default_draft=true").draft);
}

#[test]
// effect-witness: SET-GIT-PR-DEFAULT-GENERATE-ON-OPEN
fn git_pr_default_generate_on_open() {
    assert_eq!(compose("ai_actions_enabled=false").body, "");
    let mut f = compose("ai_actions_enabled=true");
    assert_eq!(f.body, "generated");
    f.body.clear();
    git("ai_actions_enabled=true").open(&mut f, true, None, || panic!());
}

#[test]
// effect-witness: SET-GIT-PR-DEFAULT-OPEN-AFTER-CREATE
fn git_pr_default_open_after_create() {
    assert_eq!(
        git("pr_default_open_after_create=false").after_submit(true),
        Destination::Stay
    );
    assert_eq!(
        git("pr_default_open_after_create=true").after_submit(true),
        Destination::Review
    );
}

#[test]
// effect-witness: SET-GIT-PR-DEFAULT-USE-TEMPLATE
fn git_pr_default_use_template() {
    let dir = tempfile::tempdir().unwrap();
    let name = "pull_request_template.md";
    std::fs::write(dir.path().join(name), "Steps").unwrap();
    let f = |v| {
        let mut c = Composer::default();
        git(&format!("pr_default_use_template={v}")).open(
            &mut c,
            true,
            Some((dir.path(), name)),
            || None,
        );
        c.body
    };
    assert_eq!(f(false), "");
    assert_eq!(f(true), "Steps");
}

#[test]
// effect-witness: SET-GIT-PR-AUTO-REFRESH
fn git_pr_auto_refresh() {
    let f = |v: &str| {
        git(&format!("pr_auto_refresh='{v}'")).next_poll(State::Ready, true, false, false)
    };
    assert_eq!(f("normal"), Some(Duration::from_secs(60)));
    assert_eq!(f("minimal"), Some(Duration::from_secs(600)));
    assert_eq!(f("off"), None);
}

#[test]
// effect-witness: SET-GIT-PR-BOT-AUTHOR-OVERRIDES
fn git_pr_bot_author_overrides() {
    let f = |v: &str| git(v).reviewers(&[("Sam", false), ("ci", true)]);
    assert_eq!(f("pr_bot_author_overrides=[]"), ["Sam"]);
    assert!(f("pr_bot_author_overrides=['sam']").is_empty());
}

#[test]
// effect-witness: SET-GIT-SOURCE-CONTROL-VIEW-MODE
fn git_source_control_view_mode() {
    let f = |v: &str| git(v).changes(&[r"dir/a\b"], &[]);
    assert_eq!(
        f("source_control_view_mode='list'"),
        ["changes", r"dir/a\b"]
    );
    assert_eq!(
        f("source_control_view_mode='tree'"),
        ["changes", "dir/", r"  a\b"]
    );
}

#[test]
// effect-witness: SET-GIT-SOURCE-CONTROL-GROUP-ORDER
fn git_source_control_group_order() {
    let f = |v: &str| git(v).changes(&["a"], &["b"]);
    assert_eq!(f("source_control_group_order=['changes']")[1], "a");
    assert_eq!(f("source_control_group_order=['staged']")[1], "b");
}

#[test]
// effect-witness: SET-GIT-GITHUB-CLI-TIMEOUT
fn git_github_cli_timeout() {
    let f = |ms| {
        git(&format!("github_cli_timeout={ms}")).dispatch_cli("gh", &[], |_, _, d| d.as_millis())
    };
    assert_eq!(f(10), 10);
    assert_eq!(f(500), 500);
}

#[test]
// effect-witness: SET-GIT-WORKTREE-CREATE-TIMEOUT
fn git_worktree_create_timeout() {
    assert_eq!(run("worktree_create_timeout=180000").1.as_secs(), 180);
    assert_eq!(run("worktree_create_timeout=240000").1.as_secs(), 240);
}

#[test]
// effect-witness: SET-GIT-BYPASS-CONCURRENCY-QUEUE
fn git_bypass_concurrency_queue() {
    assert!(run("bypass_concurrency_queue=false").0);
    assert!(!run("bypass_concurrency_queue=true").0);
}

#[test]
// effect-witness: SET-GIT-SKIP-BACKGROUND-REF-PACK
fn git_skip_background_ref_pack() {
    assert!(run("skip_background_ref_pack=false").2);
    assert!(!run("skip_background_ref_pack=true").2);
}
fn cleanup(raw: &str, change: impl FnOnce(&mut Candidate)) -> Result<Action, Hold> {
    let mut c = Candidate {
        id: "local:a".into(),
        members: vec![Member {
            repo: "a".into(),
            git_verified: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    change(&mut c);
    let p = Policy::from_settings(&toml::from_str(raw).unwrap(), Default::default()).unwrap();
    evaluate_cleanup_plan(&[c], &p, 2 * 86400000, true)[0].decision
}

#[test]
// effect-witness: SET-CLEANUP-AUTOMATION-RUNS
fn cleanup_automation_runs() {
    let f = |v| cleanup(&format!("automation_runs={v}"), |c| c.automation = true);
    assert_eq!(f(false), Err(Hold::NoRules));
    assert_eq!(f(true), Ok(Action::Delete));
}

#[test]
// effect-witness: SET-CLEANUP-BOT-WORKSPACES
fn cleanup_bot_workspaces() {
    let f = |v| cleanup(&format!("bot_workspaces={v}"), |c| c.bot = true);
    assert_eq!(f(false), Err(Hold::NoRules));
    assert_eq!(f(true), Ok(Action::Delete));
}

#[test]
// effect-witness: SET-CLEANUP-ORCHESTRATION-WORKERS
fn cleanup_orchestration_workers() {
    let f = |v| cleanup(&format!("orchestration_workers={v}"), |c| c.worker = true);
    assert_eq!(f(false), Err(Hold::NoRules));
    assert_eq!(f(true), Ok(Action::Delete));
}

#[test]
// effect-witness: SET-CLEANUP-MERGED
fn cleanup_merged() {
    let f = |v| cleanup(&format!("merged={v}"), |c| c.members[0].merged = true);
    assert_eq!(f(false), Err(Hold::NoRules));
    assert_eq!(f(true), Ok(Action::Delete));
}

#[test]
// effect-witness: SET-CLEANUP-INACTIVE
fn cleanup_inactive() {
    let f = |days| {
        cleanup(
            &format!("inactive={{enabled=true,after_days={days}}}"),
            |_| {},
        )
    };
    assert_eq!(f(3), Err(Hold::Unmatched));
    assert_eq!(f(1), Ok(Action::Delete));
}

#[test]
// effect-witness: SET-CLEANUP-UNCHANGED
fn cleanup_unchanged() {
    let f = |days| {
        cleanup(
            &format!("unchanged={{enabled=true,after_days={days}}}"),
            |c| c.members[0].unchanged = true,
        )
    };
    assert_eq!(f(3), Err(Hold::Unmatched));
    assert_eq!(f(1), Ok(Action::Delete));
}

#[test]
// effect-witness: SET-CLEANUP-KEEP-IGNORED-FILES
fn cleanup_keep_ignored_files() {
    let f = |v| {
        cleanup(&format!("merged=true\nkeep_ignored_files='{v}'"), |c| {
            c.members[0].merged = true;
            c.members[0].holds.insert(Hold::LocalFiles);
        })
    };
    assert_eq!(f("uncommitted"), Ok(Action::Delete));
    assert_eq!(f("any-local-files"), Err(Hold::LocalFiles));
}

#[test]
fn structured_git_preferences_keep_unrelated_values() {
    for key in ["branch_prefix", "custom_prefix"] {
        let prefs = git(&format!(
            "branch_prefix_strategy='custom-prefix'\n{key}='team'\nsource_control_group_order='staged-first'\nai_action_recipes={{unknown=true}}\npr_bot_author_overrides=['  ci  ']"
        ));
        assert_eq!(prefs.branch_prefix("", false).unwrap(), "team");
        assert_eq!(prefs.changes(&["a"], &["b"])[0], "staged");
        assert_eq!(
            prefs.reviewers(&[
                (" CI", false),
                ("Someone[Bot]", false),
                (" CodeRabbitAI", false),
                (" human ", false),
                (&"x".repeat(256), false)
            ]),
            ["human"]
        );
    }
    assert!(
        git("custom_prefix='bad..ref'")
            .branch_prefix("", false)
            .is_err()
    );
}
