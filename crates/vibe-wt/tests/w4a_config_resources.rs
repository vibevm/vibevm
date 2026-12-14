#![deny(unsafe_code)]
use std::{fs, process::Command};
#[cfg(unix)]
mod lifecycle {
    use super::*;
    use std::path::{Path, PathBuf};
    use vibe_wt::{
        config::{ApprovalsStore, ResolvedConfig, ResourceSpec, WtConfigLayer, load_user_prefs},
        error::WtError,
        git::RepoContext,
        hooks::{HookContext, resources::*, unreleased::*},
        ops_inspect::run_revoke_approvals,
        slots::{SlotAllocator, SlotState},
    };
    fn git(dir: &Path, args: &[&str]) {
        assert!(
            Command::new("git")
                .current_dir(dir)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    fn fixture(config: &str) -> (tempfile::TempDir, RepoContext, PathBuf, WtEnv) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("repo");
        fs::create_dir(&root).unwrap();
        git(&root, &["init", "-qb", "main"]);
        fs::write(root.join(".vwt.toml"), config).unwrap();
        git(&root, &["add", ".vwt.toml"]);
        git(
            &root,
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.org",
                "commit",
                "-qm",
                "init",
            ],
        );
        git(&root, &["worktree", "add", "-qb", "feat/res", "../wt"]);
        let repo = RepoContext::discover(&root).unwrap();
        let mut env = WtEnv::empty();
        env.xdg_config_home = Some(tmp.path().join("xdg"));
        let wt = tmp.path().join("wt");
        (tmp, repo, wt, env)
    }
    fn store(env: &WtEnv) -> ApprovalsStore {
        ApprovalsStore::load(&env.approvals_path().unwrap()).unwrap()
    }
    fn approve(root: &Path, env: &WtEnv, commands: Vec<String>) {
        run_approvals(root, env, &ApprovalsAction::Add { commands }).unwrap();
    }
    fn snapshot(path: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let mut out = vec![];
        if path.exists() {
            out.push((path.to_owned(), vec![]));
            for file in fs::read_dir(path).unwrap() {
                let p = file.unwrap().path();
                if p.is_dir() {
                    out.extend(snapshot(&p));
                } else {
                    out.push((p.clone(), fs::read(p).unwrap()));
                }
            }
        }
        out.sort();
        out
    }
    #[test]
    fn user_prefs_lifetime_isolation_whitespace_templates_revoke_and_readonly_status_zero_writes() {
        let raw = r#"[lifetime]
default='manual'
auto_prune=false
sleep_after='0d'
[[resource]]
name='db'
up='  echo padded-{{ slot }}  '
down='true'
check='   '
"#;
        let (_tmp, repo, wt, env) = fixture(raw);
        let root = &repo.repo_root;
        let key = repo.git_common_dir.to_string_lossy();
        let prefs = load_user_prefs(&env).unwrap();
        assert_eq!(prefs.lifetime_default, "merged");
        assert!(!prefs.lifetime_auto_prune);
        assert_eq!(prefs.lifetime_sleep_after_secs, None);
        let path = env.user_config_path().unwrap();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        for bad in [
            "default='bad'",
            "default='0d'",
            "sleep_after=' '",
            "sleep_after='0s'",
        ] {
            fs::write(&path, format!("[lifetime]\n{bad}")).unwrap();
            assert!(matches!(
                load_user_prefs(&env),
                Err(WtError::ConfigParse { .. })
            ));
        }
        fs::write(
            &path,
            "[lifetime]\ndefault='7d'\nauto_prune=true\nsleep_after='3d'",
        )
        .unwrap();
        let prefs = load_user_prefs(&env).unwrap();
        assert_eq!(prefs.lifetime_default, "7d");
        assert!(prefs.lifetime_auto_prune);
        assert_eq!(prefs.lifetime_sleep_after_secs, Some(3 * 86400));
        let layer: WtConfigLayer = toml::from_str(raw).unwrap();
        assert!(layer.resources[0].check.is_none());
        let encoded = toml::to_string(&layer).unwrap();
        assert!(!encoded.contains("lifetime"));
        assert_eq!(layer, toml::from_str(&encoded).unwrap());
        let cfg = ResolvedConfig::load(&repo, Some(root), &env, &Default::default()).unwrap();
        assert_eq!(cfg.resources, layer.resources);
        approve(root, &env, vec![]);
        let up = "  echo padded-{{ slot }}  ";
        assert!(store(&env).is_approved(&key, up));
        assert!(!store(&env).is_approved(&key, up.trim()));
        collect_approved_resources(
            &repo,
            &cfg.resources,
            &store(&env),
            false,
            false,
            true,
            true,
        )
        .unwrap();
        run_revoke_approvals(root, &env, &[up.into()], false).unwrap();
        assert!(!store(&env).is_approved(&key, up));
        fs::write(
            wt.join(".vwt.toml"),
            r#"[[resource]]
name='db'
up='echo {{ slot }}'
down='true'
check='true'
[[resource]]
name='other'
up='true'
down='true'
check='{{ unclosed_malformed'
"#,
        )
        .unwrap();
        let vwt = repo.git_common_dir.join("vwt");
        let before = snapshot(&vwt);
        let status = run_resources_status(&wt, &env, None).unwrap();
        assert_eq!(snapshot(&vwt), before);
        assert_eq!(status.slot, None);
        let db = &status.declared[0];
        assert!(db.rendered_up.is_none() && db.render_error.is_some());
        assert_eq!(db.state, ResourceHealthState::Up);
        let other = &status.declared[1];
        assert!(other.rendered_check.is_none() && other.render_error.is_none());
        assert_eq!(other.state, ResourceHealthState::Unapproved);
    }
    #[test]
    fn resources_phase_isolation_reverse_down_unconditional_slot_quarantine_tamper_guard_replacement_race_and_render_failure_retry()
     {
        let raw = r#"port_stride=100
[[resource]]
name='db'
up='echo db-{{ slot }}-$VWT_PORT_OFFSET >> "$VWT_REPO_ROOT/log"; touch db'
down='echo stop-db >> "$VWT_REPO_ROOT/log"; test -f "$VWT_REPO_ROOT/fixed"'
check='test -f db'
[[resource]]
name='redis'
up='echo redis-$VWT_SLOT-{{ port_offset }} >> "$VWT_REPO_ROOT/log"; touch redis'
down='echo stop-redis >> "$VWT_REPO_ROOT/log"'
check='test -f redis'
"#;
        let (tmp, repo, wt, env) = fixture(raw);
        let root = &repo.repo_root;
        let common = &repo.git_common_dir;
        let key = common.to_string_lossy();
        let alloc = SlotAllocator::new(common, &repo.repo_name, 100);
        let allocate = |branch, primary| alloc.allocate(&wt, branch, primary, &[]).unwrap().slot;
        assert_eq!(allocate("feat/res", false), 1);
        let state = fs::read_to_string(alloc.state_path()).unwrap();
        let specs = toml::from_str::<WtConfigLayer>(raw).unwrap().resources;
        approve(root, &env, vec![]);
        let mut ctx = HookContext {
            repo: repo.repo_name.clone(),
            repo_root: root.clone(),
            worktree_path: wt.clone(),
            branch: "feat/res".into(),
            target_branch: Some("main".into()),
            slot: Some(1),
            port_offset: Some(100),
        };
        let plan = |up, down| {
            collect_approved_resources(&repo, &specs, &store(&env), false, false, up, down).unwrap()
        };
        assert!(matches!(
            plan(true, false).run_down_recording_failures(common, &ctx, true),
            Err(WtError::InvalidInput { .. })
        ));
        assert!(matches!(
            plan(false, true).run_up(&ctx, true),
            Err(WtError::InvalidInput { .. })
        ));
        let both = plan(true, true);
        assert_eq!(
            both.run_up(&ctx, true).unwrap(),
            preview_resources(&specs, &ctx, Some(&key), false).unwrap()
        );
        let report = run_resources_status(&wt, &env, None).unwrap();
        assert_eq!(report.slot, Some(1));
        assert_eq!(report.declared.len(), 2);
        assert!(
            report
                .declared
                .iter()
                .all(|d| d.state == ResourceHealthState::Up)
        );
        let out = both
            .run_down_recording_failures(common, &ctx, true)
            .unwrap();
        assert_eq!(
            fs::read_to_string(root.join("log")).unwrap(),
            "db-1-100\nredis-1-100\nstop-redis\nstop-db\n"
        );
        assert_eq!(out.released[0].name, "redis");
        let saved = out.unreleased[0].clone();
        assert_eq!(saved.name, "db");
        assert!(saved.revision_nonce > 0);
        assert_eq!(
            resolve_unreleased_selector(common, "slot:1").unwrap(),
            saved
        );
        assert_eq!(allocate("feat/res", false), 2);
        let mut stale: SlotState = toml::from_str(&state).unwrap();
        stale.allocations[0].is_primary = true;
        let bytes = toml::to_string(&stale).unwrap();
        fs::write(alloc.state_path(), &bytes).unwrap();
        assert_eq!(allocate("feat/res2", false), 2);
        fs::write(alloc.state_path(), bytes).unwrap();
        assert_eq!(allocate("main", true), 0);
        alloc.release(&wt).unwrap();
        git(root, &["worktree", "remove", "--force", "../wt"]);
        fs::create_dir(&wt).unwrap();
        assert_eq!(allocate("feat/recreated", false), 2);
        alloc.release(&wt).unwrap();
        fs::remove_dir(&wt).unwrap();
        let foreign = tmp.path().join("foreign");
        let exact = || alloc.can_claim_exact_slot_unlocked(&repo, &foreign, 1);
        assert!(exact().unwrap_err().to_string().contains("quarantined"));
        assert!(
            alloc
                .reserve_exact_slot(&repo, &foreign, "foreign", 1, false)
                .err()
                .unwrap()
                .to_string()
                .contains("quarantined")
        );
        let ledger = common.join("vwt/resources/unreleased.json");
        let original = fs::read(&ledger).unwrap();
        let mut doc: serde_json::Value = serde_json::from_slice(&original).unwrap();
        doc["entries"][0]["rendered_down"] = serde_json::json!("touch tampered");
        fs::write(&ledger, serde_json::to_vec(&doc).unwrap()).unwrap();
        let retry = |id: &str, yes| run_resources_down_retry(root, &env, id, yes, false, true);
        assert!(
            matches!(retry("db",false),Err(WtError::SafetyGate{gate,..}) if gate=="resource-tamper")
        );
        assert!(!root.join("tampered").exists());
        assert!(!remove_unreleased_matching(common, &saved).unwrap());
        fs::write(&ledger, original).unwrap();
        let latest = record_unreleased(common, saved.clone()).unwrap();
        assert!(latest.revision_nonce > saved.revision_nonce);
        assert!(!remove_unreleased_matching(common, &saved).unwrap());
        assert_eq!(list_unreleased_readonly(common).unwrap(), [latest.clone()]);
        assert!(quarantined_slots(common).unwrap().contains(&1));
        fs::write(root.join("fixed"), "").unwrap();
        run_revoke_approvals(root, &env, &[specs[0].down.clone()], false).unwrap();
        assert!(matches!(
            retry("1", false),
            Err(WtError::HookApprovalRequired { .. })
        ));
        assert_eq!(retry(&latest.id, true).unwrap(), latest);
        assert!(!store(&env).is_approved(&key, &specs[0].down));
        assert!(list_unreleased_readonly(common).unwrap().is_empty());
        exact().unwrap();
        assert_eq!(allocate("feat/again", false), 1);
        let spec = ResourceSpec {
            down: "true {{ slot }}".into(),
            ..specs[0].clone()
        };
        approve(root, &env, vec![spec.down.clone()]);
        let before = fs::read(env.approvals_path().unwrap()).unwrap();
        ctx.slot = None;
        ctx.port_offset = None;
        let mut failed =
            collect_approved_resources(&repo, &[spec], &store(&env), false, false, false, true)
                .unwrap()
                .run_down_recording_failures(common, &ctx, true)
                .unwrap()
                .unreleased
                .remove(0);
        assert!(failed.rendered_down.is_none());
        failed.slot = Some(3);
        record_unreleased(common, failed).unwrap();
        assert!(
            matches!(retry("db",false),Err(WtError::HookApprovalRequired{phase,..}) if phase=="resource-down-recovered")
        );
        assert!(quarantined_slots(common).unwrap().contains(&3));
        retry("db", true).unwrap();
        assert!(quarantined_slots(common).unwrap().is_empty());
        assert_eq!(fs::read(env.approvals_path().unwrap()).unwrap(), before);
    }
}

use vibe_wt::{
    WtEnv,
    ops_inspect::{ApprovalsAction, run_approvals},
};

#[test]
fn step0_red_hooks_approve_includes_declared_resources() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    assert!(
        Command::new("git")
            .current_dir(&repo)
            .args(["init", "-qb", "main"])
            .status()
            .unwrap()
            .success()
    );
    fs::write(
        repo.join(".vwt.toml"),
        "[[resource]]\nname = 'db'\nup = 'echo up-{{ slot }}'\ndown = 'echo down-{{ slot }}'\ncheck = 'echo check-{{ slot }}'\n",
    )
    .unwrap();
    let mut env = WtEnv::empty();
    env.xdg_config_home = Some(tmp.path().join("xdg"));
    let rep = run_approvals(
        &repo,
        &env,
        &ApprovalsAction::Add {
            commands: Vec::new(),
        },
    )
    .unwrap();
    let approved = rep.projects.values().next().cloned().unwrap_or_default();
    for cmd in [
        "echo up-{{ slot }}",
        "echo down-{{ slot }}",
        "echo check-{{ slot }}",
    ] {
        assert!(
            approved.iter().any(|c| c == cmd),
            "missing {cmd} in {approved:?}"
        );
    }
}
