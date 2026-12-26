#![deny(unsafe_code)]
use serde_json::json;
use std::{path::Path, process::Command};
use vibe_wt::{
    cli::EvalContext,
    config::{ApprovalsStore, HooksConfig},
    git::RepoContext,
    hooks::{HookContext, HookPhase, HookPlan, cancel_hook, hook_logs, hook_status, run_pipeline},
    template::eval_template,
};
#[test]
fn legacy_order_unknown_and_missing() {
    let vars = json!({"repo":"{branch}","branch":"{slot}","slot":5});
    for kind in [EvalContext::Path, EvalContext::Hook, EvalContext::Text] {
        assert_eq!(
            eval_template("{repo}/{unknown}", kind, &vars, "cli", "template").unwrap(),
            "5/{unknown}"
        );
    }
    let v = json!({});
    assert_eq!(
        eval_template("{slot}:{worktree}", EvalContext::Path, &v, "cli", "x").unwrap(),
        "0:{worktree}"
    );
    assert_eq!(
        eval_template("{slot}:{worktree}", EvalContext::Hook, &v, "cli", "x").unwrap(),
        ":"
    );
}
#[cfg(feature = "jinja")]
#[test]
fn sandbox() {
    let eval = |s: &str| {
        eval_template(
            s,
            EvalContext::Text,
            &json!({"branch":"feature/auth","vars":{"id":42}}),
            "project",
            "path",
        )
    };
    assert_eq!(
        eval("{repo}-{{ branch | codename }}-{{ vars.id }}").unwrap(),
        "{repo}-malleable-opah-42"
    );
    assert_eq!(
        eval("{% if branch %}ok{% endif %}{# hidden #}").unwrap(),
        "ok"
    );
    for s in [
        "{{ missing }}",
        "{{ missing | tojson }}",
        "{{ env('HOME') }}",
        "{% include 'other' %}",
        "{% for i in range(100000) %}x{% endfor %}",
    ] {
        let msg = eval(s).unwrap_err().to_string();
        assert!(
            msg.contains("project:path") && msg.contains("available variables"),
            "{msg}"
        );
    }
    assert!(eval(&format!("{{# #}}{}", "a".repeat(16384))).is_err());
    assert!(
        eval("{% for i in range(2000) %}abcdefghijklmnopqrstuvwxyz0123456789{% endfor %}").is_err()
    );
}
#[cfg(not(feature = "jinja"))]
#[test]
fn unavailable() {
    for s in ["{{ x }}", "{# x #}", "{% raw %}x{% endraw %}"] {
        assert!(matches!(
            eval_template(s, EvalContext::Path, &json!({}), "cli", "x"),
            Err(vibe_wt::error::WtError::FeatureUnavailable {
                feature: "jinja",
                ..
            })
        ));
    }
}
#[test]
fn approval_migration() {
    let d = tempfile::tempdir().unwrap();
    let (repo, _) = repo_ctx(d.path());
    let key = repo.git_common_dir.to_str().unwrap();
    let raw = "echo {{ branch }}";
    let mut legacy = ApprovalsStore::default();
    legacy.projects.insert(key.into(), vec![raw.into()]);
    let p = d.path().join("approvals.toml");
    std::fs::write(&p, toml::to_string(&legacy).unwrap()).unwrap();
    let mut store = ApprovalsStore::load(&p).unwrap();
    assert!(!store.is_approved(key, raw));
    store.approve(key, raw).unwrap();
    assert!(!p.exists());
    let p = d.path().join("settings.toml");
    store.save(&p).unwrap();
    assert!(ApprovalsStore::load(&p).unwrap().is_approved(key, raw));
}
fn repo_ctx(dir: &Path) -> (RepoContext, HookContext) {
    assert!(
        Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir)
            .status()
            .unwrap()
            .success()
    );
    let r = RepoContext::discover(dir).unwrap();
    let c = HookContext {
        repo: r.repo_name.clone(),
        repo_root: r.repo_root.clone(),
        worktree_path: r.worktree_root.clone().unwrap(),
        branch: "feat".into(),
        target_branch: None,
        slot: Some(3),
        port_offset: Some(300),
    };
    (r, c)
}
fn plan(r: &RepoContext, raw: &str) -> vibe_wt::hooks::ApprovedHookPlan {
    let hooks = HooksConfig {
        post_init: vec![raw.into()],
        ..Default::default()
    };
    HookPlan::from_hooks(
        r.git_common_dir.to_str().unwrap(),
        &hooks,
        &[HookPhase::PostInit],
    )
    .approve(&ApprovalsStore::default(), true, false)
    .unwrap()
}
#[test]
fn detached_snapshot_and_controls() {
    let d = tempfile::tempdir().unwrap();
    let (r, c) = repo_ctx(d.path());
    let h = &r.git_common_dir;
    let plan = plan(&r, "git --version");
    let id = plan
        .dispatch_pipeline(HookPhase::PostInit, &c, h, |digest, body| {
            assert!(run_pipeline(body, &"0".repeat(64)).is_err());
            let mut v: serde_json::Value = serde_json::from_slice(body).unwrap();
            v["steps"][0]["command"] = json!("bad");
            assert!(run_pipeline(serde_json::to_vec(&v).unwrap().as_slice(), digest).is_err());
            std::fs::write(d.path().join(".vwt.toml"), "invalid TOML [[[").unwrap();
            run_pipeline(body, digest)?;
            assert!(run_pipeline(body, digest).is_err());
            Ok(())
        })
        .unwrap();
    let s = hook_status(h, Some(&id)).unwrap();
    assert_eq!(s["state"], "succeeded");
    assert_eq!(s["exit_code"], 0);
    let ix = hook_status(h, None).unwrap();
    assert_eq!(
        ix["worktrees"][c.worktree_path.to_str().unwrap()]["latest"],
        id
    );
    let mut out = Vec::new();
    hook_logs(h, &id, true, &mut out).unwrap();
    assert!(String::from_utf8(out).unwrap().contains("git version"));
    cancel_hook(h, &id).unwrap();
    assert!(cancel_hook(h, "../bad").is_err());
    assert!(
        plan.dispatch_pipeline(HookPhase::PreInit, &c, h, |_, _| panic!())
            .is_err()
    );
}
#[test]
fn lost_supervisor_is_orphaned() {
    let d = tempfile::tempdir().unwrap();
    let (r, c) = repo_ctx(d.path());
    let id = plan(&r, "git --version")
        .dispatch_pipeline(HookPhase::PostInit, &c, &r.git_common_dir, |_, _| Ok(()))
        .unwrap();
    assert_eq!(
        hook_status(&r.git_common_dir, Some(&id)).unwrap()["state"],
        "orphaned"
    );
}
#[cfg(unix)]
#[test]
fn cancel_active_owned_group() {
    use std::{thread, time::Duration};
    let d = tempfile::tempdir().unwrap();
    let (r, c) = repo_ctx(d.path());
    let h = &r.git_common_dir;
    plan(&r, "sleep 30")
        .dispatch_pipeline(HookPhase::PostInit, &c, h, |digest, body| {
            let v: serde_json::Value = serde_json::from_slice(body).unwrap();
            let id = v["id"].as_str().unwrap();
            thread::scope(|scope| {
                let t = scope.spawn(|| run_pipeline(body, digest));
                for _ in 0..200 {
                    if hook_status(h, Some(id)).unwrap()["state"] == "running" {
                        break;
                    }
                    thread::sleep(Duration::from_millis(5));
                }
                cancel_hook(h, id).unwrap();
                t.join().unwrap().unwrap();
            });
            assert_eq!(hook_status(h, Some(id)).unwrap()["state"], "cancelled");
            Ok(())
        })
        .unwrap();
}

#[cfg(unix)]
#[test]
fn flood_rotates_and_sanitizes() {
    let d = tempfile::tempdir().unwrap();
    let (r, c) = repo_ctx(d.path());
    let raw = r#"dd if=/dev/zero bs=1048576 count=5 2>/dev/null; printf '\033[31m' >&2"#;
    let id = plan(&r, raw)
        .dispatch_pipeline(
            HookPhase::PostInit,
            &c,
            &r.git_common_dir,
            |digest, body| run_pipeline(body, digest),
        )
        .unwrap();
    let s = hook_status(&r.git_common_dir, Some(&id)).unwrap();
    assert_eq!(s["state"], "succeeded");
    assert!(s["lost_bytes"].as_u64().unwrap() >= 1048576);
    let dir = r.git_common_dir.join("vwt/hooks/runs").join(&id);
    let segments: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(Result::unwrap)
        .filter(|e| e.file_name().to_string_lossy().starts_with("log-"))
        .collect();
    assert_eq!(segments.len(), 4);
    assert!(
        segments
            .iter()
            .all(|e| e.metadata().unwrap().len() <= 1048576)
    );
    let mut out = Vec::new();
    hook_logs(&r.git_common_dir, &id, false, &mut out).unwrap();
    assert!(!out.contains(&27) && !out.contains(&0));
}
