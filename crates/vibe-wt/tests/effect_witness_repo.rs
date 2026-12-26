#![deny(unsafe_code)]
use std::{fs, path::Path, process::Command};
use vibe_wt::{
    WtEnv,
    recipe::{
        catalog::{Kind, Project},
        digest,
        dispatch::{Failure, ScriptPlan, Selection},
        import,
        task::{self, Member},
    },
};
fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(root)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
fn repo() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    git(d.path(), &["init", "-q"]);
    fs::create_dir(d.path().join(".vibe")).unwrap();
    d
}
fn set(p: &Path, doc: &str) {
    fs::write(
        p.join(".vibe/settings.local.toml"),
        format!("[agents.repo]\n{doc}\n"),
    )
    .unwrap();
}
fn planned(p: &Path, s: Selection) -> Option<String> {
    match ScriptPlan::prepare(p, &WtEnv::empty(), s) {
        Err(Failure::Trust(t)) => Some(t.script_hash),
        Ok(plan) => {
            assert!(plan.scripts().is_empty());
            None
        }
        Err(e) => panic!("{e:?}"),
    }
}
// effect-witness: SET-REPO-YAML-SCRIPTS
// effect-witness: SET-REPO-YAML-COMMANDS
// effect-witness: SET-REPO-YAML-ISSUE-COMMAND
// effect-witness: SET-REPO-HOOK-LOCAL-SCRIPTS
#[test]
fn exact_script_requiring_consent_changes() {
    let d = repo();
    let p = d.path();
    for (template, selection) in [
        ("yaml_scripts={setup=['@']}", Selection::Setup),
        (
            "yaml_commands={build='@'}",
            Selection::Companion("build".into()),
        ),
        (
            "yaml_issue_command='@'",
            Selection::Companion("issue".into()),
        ),
        (
            "hook_command_source_policy='local-only'\nhook_local_scripts={setup=['@']}",
            Selection::Setup,
        ),
    ] {
        for script in ["first", "second"] {
            set(p, &template.replace('@', script));
            assert_eq!(
                planned(p, selection.clone()),
                Some(digest(script.as_bytes()))
            );
        }
    }
}
// effect-witness: SET-REPO-HOOK-COMMAND-SOURCE-POLICY
// effect-witness: SET-REPO-HOOK-SETUP-RUN-POLICY
// effect-witness: SET-REPO-HOOK-TRUST-APPROVALS
#[test]
fn source_skip_and_revocation_change_preflight_without_granting_consent() {
    let d = repo();
    let p = d.path();
    let scripts = "yaml_scripts={setup=['shared']}\nhook_local_scripts={setup=['local']}";
    for (mode, script) in [("shared-only", "shared"), ("local-only", "local")] {
        set(
            p,
            &format!("{scripts}\nhook_command_source_policy='{mode}'"),
        );
        assert_eq!(
            planned(p, Selection::Setup),
            Some(digest(script.as_bytes()))
        );
    }
    set(
        p,
        &format!("{scripts}\nhook_setup_run_policy='run-by-default'"),
    );
    assert!(planned(p, Selection::Setup).is_some());
    set(
        p,
        &format!("{scripts}\nhook_setup_run_policy='skip-by-default'"),
    );
    assert!(planned(p, Selection::Setup).is_none());
    for allow in [true, false] {
        set(
            p,
            &format!(
                "{scripts}\nhook_trust_approvals={{'{}'={allow}}}",
                digest(b"shared")
            ),
        );
        let result = ScriptPlan::prepare(p, &WtEnv::empty(), Selection::Setup);
        if allow {
            assert!(matches!(result, Err(Failure::Trust(_))))
        } else {
            assert!(matches!(result, Err(Failure::Recipe(_))))
        }
    }
}
// effect-witness: SET-REPO-YAML-DEFAULT-TABS
#[test]
fn tab_resolves_to_terminal_or_companion() {
    let d = repo();
    let p = d.path();
    for (title, kind) in [("shell", "terminal"), ("build", "companion")] {
        set(
            p,
            &format!("yaml_commands={{build='make'}}\nyaml_default_tabs=['{title}']"),
        );
        let w = import::effective(p, &WtEnv::empty()).unwrap().unwrap();
        assert_eq!(w.default_tabs[0].kind, kind);
    }
}
// effect-witness: SET-REPO-DISPLAY-NAME-AND-SHORTCODE
// effect-witness: SET-REPO-HIDE-FROM-SIDEBAR
// effect-witness: SET-REPO-ICON-AND-COLOR
#[test]
fn catalog_projects_identity_color_and_visibility() {
    let d = repo();
    let p = d.path();
    for (name, hidden, color, expected, mono) in [
        ("Alpha", false, "#ABC", "#aabbcc", "AL"),
        ("Beta", true, "#F00", "#ff0000", "BE"),
    ] {
        fs::write(p.join(".vibe/settings.toml"),format!("[agents.repo]\ndisplay_name_and_shortcode={{name='{name}'}}\nhide_from_sidebar={hidden}\nicon_and_color={{color='{color}'}}\nyaml_scripts={{setup=['forbidden']}}" )).unwrap();
        set(p, &format!("hide_from_sidebar={hidden}"));
        let mut catalog = vibe_wt::recipe::catalog::Catalog::default();
        assert!(catalog.insert(Project::new(p, Kind::Git, "local")));
        let row = &catalog.rows[0];
        assert_eq!(row.monogram(), mono);
        assert_eq!(row.color, expected);
        assert_eq!(
            catalog.rows.iter().filter(|r| !r.hidden).count(),
            usize::from(!hidden)
        );
        assert!(import::effective(p, &WtEnv::empty()).unwrap().is_none());
    }
}
// effect-witness: SET-REPO-INITIAL-BASE-REF
// effect-witness: SET-REPO-YAML-WORKTREE-DEFAULTS
#[test]
fn task_checkout_tracks_selected_revision() {
    let d = repo();
    let p = d.path();
    let out = tempfile::tempdir().unwrap();
    for tag in ["early", "late"] {
        fs::write(p.join("version"), tag).unwrap();
        git(p, &["add", "version"]);
        git(p, &["commit", "-qm", tag]);
        git(p, &["tag", tag]);
    }
    for (i, key) in ["initial_base_ref='@'", "yaml_worktree_defaults={base='@'}"]
        .iter()
        .enumerate()
    {
        for tag in ["early", "late"] {
            set(p, &key.replace('@', tag));
            let branch = format!("test-{i}-{tag}");
            let task = task::materialize(
                &out.path().join(&branch),
                &branch,
                &[Member {
                    source: p.into(),
                    relative: "project".into(),
                    folder: false,
                    base: None,
                }],
            )
            .unwrap();
            assert_eq!(
                fs::read_to_string(task.members[0].path.join("version")).unwrap(),
                tag
            );
        }
    }
}

#[test]
fn structured_launch_and_scoped_host_approval() {
    let d = repo();
    let p = d.path();
    let host = tempfile::tempdir().unwrap();
    let mut env = WtEnv::empty();
    env.vibe_settings = Some(host.path().into());
    set(
        p,
        r#"yaml_commands=[{name="serve",command="serve",description="Preview",port=8080,icon="web"}]
yaml_default_tabs=[{title="Dev",color='#abc',command="serve"}]
yaml_scripts={setup=["serve"]}"#,
    );
    let menu = vibe_wt::recipe::preferences::launch_menu(p, &env).unwrap();
    assert_eq!(menu.commands["serve"].port.unwrap().get(), 8080);
    assert_eq!(menu.commands["serve"].icon.as_deref(), Some("web"));
    assert_eq!(menu.tabs[0].1.as_deref(), Some("#abc"));
    let selection = Selection::Companion(menu.tabs[0].0.companion_id.clone().unwrap());
    assert!(matches!(
        ScriptPlan::prepare(p, &env, selection.clone()),
        Err(Failure::Trust(_))
    ));
    let key = digest(
        vibe_wt::RepoContext::discover(p)
            .unwrap()
            .git_common_dir
            .to_str()
            .unwrap()
            .as_bytes(),
    );
    let grant = |text: &str| {
        fs::write(host.path().join("settings.toml"),format!("[agents.repo.hook_trust_approvals.{key}.commands]\ncontent_hash='{}'\napproved_at=1",digest(text.as_bytes()))).unwrap()
    };
    grant("serve");
    let plan = ScriptPlan::prepare_tab(p, &env, 0).unwrap().unwrap();
    assert_eq!(plan.scripts(), ["serve"]);
    assert!(matches!(
        ScriptPlan::prepare(p, &env, Selection::Setup),
        Err(Failure::Trust(_))
    ));
    grant("serve ");
    assert!(matches!(
        plan.dispatch(&env, |_, _| panic!()),
        Err(Failure::Trust(_))
    ));
}
#[test]
fn reload_catalog_honors_personal_visibility_and_refreshes_identity() {
    use vibe_wt::recipe::catalog::Catalog;
    let d = repo();
    let p = d.path();
    let host = tempfile::tempdir().unwrap();
    let mut env = WtEnv::empty();
    env.home = Some(host.path().into());
    let shared = |name: &str| {
        fs::write(p.join(".vibe/settings.toml"),format!("[agents.repo]\nhide_from_sidebar=true\ndisplay_name_and_shortcode={{name='{name}',shortcode='ab'}}\nicon_and_color={{icon='x',color='#abc'}}" )).unwrap()
    };
    shared("first");
    Catalog::update(&env, |c| {
        assert!(c.insert(Project::new(p, Kind::Git, "local")));
        assert!(!c.rows[0].hidden);
        Ok(())
    })
    .unwrap();
    shared("second");
    set(p, "hide_from_sidebar=true");
    let c = Catalog::load(&env).unwrap();
    let row = &c.rows[0];
    assert!(row.hidden);
    assert_eq!(row.name, "second");
    assert_eq!(row.shortcode.as_deref(), Some("AB"));
    assert_eq!(row.icon.as_deref(), Some("x"));
}
#[cfg(unix)]
#[test]
fn worktree_defaults_copy_untracked_and_share_directory() {
    let d = repo();
    let p = d.path();
    let out = tempfile::tempdir().unwrap();
    git(p, &["commit", "--allow-empty", "-qm", "base"]);
    fs::create_dir(p.join("cache")).unwrap();
    fs::write(p.join("notes"), "original").unwrap();
    let make = |branch: &str| {
        task::materialize(
            &out.path().join(branch),
            branch,
            &[Member {
                source: p.into(),
                relative: "project".into(),
                folder: false,
                base: None,
            }],
        )
    };
    set(
        p,
        "yaml_worktree_defaults={shared_directories=['cache'],untracked_includes=['notes']}",
    );
    let task = make("good").unwrap();
    let root = &task.members[0].path;
    assert_eq!(
        root.join("cache").canonicalize().unwrap(),
        p.join("cache").canonicalize().unwrap()
    );
    assert_eq!(fs::read_to_string(root.join("notes")).unwrap(), "original");
    set(
        p,
        "yaml_worktree_defaults={untracked_includes=['.git/config']}",
    );
    assert!(make("bad").is_err());
    assert!(!out.path().join("bad").exists());
}

#[test]
fn switch_and_prune_use_host_preferences() {
    use vibe_wt::{PruneOptions, SwitchOptions, run_prune, run_switch};
    let d = repo();
    let p = d.path();
    let host = tempfile::tempdir().unwrap();
    git(p, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    git(p, &["commit", "--allow-empty", "-qm", "base"]);
    let mut env = WtEnv::empty();
    env.vibe_settings = Some(host.path().into());
    env.home = Some(host.path().into());
    let settings = host.path().join("settings.toml");
    let opts = SwitchOptions {
        target: "topic".into(),
        create: true,
        no_init: true,
        path: Some(host.path().join("topic")),
        ..Default::default()
    };
    fs::write(&settings, "[agents.git]\nworktree_create_timeout='invalid'").unwrap();
    assert!(run_switch(p, &env, &opts).is_err());
    assert!(!opts.path.as_ref().unwrap().exists());
    fs::write(&settings,"[agents.git]\nworktree_create_timeout=250000\nbypass_concurrency_queue=true\nskip_background_ref_pack=true").unwrap();
    let result = run_switch(p, &env, &opts).unwrap();
    assert!(result.created);
    assert!(!p.join(".git/packed-refs").exists());
    let prune = |merged: bool| {
        fs::write(
            &settings,
            format!("[agents.cleanup]\nmerged={merged}\nkeep_ignored_files='uncommitted'"),
        )
        .unwrap();
        run_prune(
            p,
            &env,
            &PruneOptions {
                min_age_secs: 0,
                dry_run: true,
                ..Default::default()
            },
        )
        .unwrap()
    };
    assert!(prune(false).candidates.is_empty());
    let allowed = prune(true);
    assert_eq!(allowed.candidates.len(), 1, "{:?}", allowed.skipped);
}
