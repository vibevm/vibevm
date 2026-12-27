#![deny(unsafe_code)]
use std::path::Path;
use vibe_agents::{
    Tier1Agent::{Claude, Codex},
    catalog::{launch::*, preflight::*},
    hooks::server::Endpoint,
};
fn isolated(test: &str, run: impl FnOnce(&Path)) {
    if std::env::var_os("EFFECT_HOST_CHILD").is_some() {
        run(Path::new("settings.toml"));
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test])
        .env("EFFECT_HOST_CHILD", "1")
        .env("VIBE_SETTINGS", dir.path())
        .current_dir(dir.path())
        .status()
        .unwrap();
    assert!(status.success());
}
fn write(path: &Path, setting: &str) {
    std::fs::write(path, format!("[agents]\n{setting}\n")).unwrap();
}
fn build(path: &Path, setting: &str) -> Result<LaunchPlan, &'static str> {
    write(path, setting);
    let check = Check {
        agent: Claude,
        status: Verdict::Ready,
        executable: Some("claude".into()),
        version: None,
        minimum_version: None,
        model_flag: true,
    };
    let endpoint = Endpoint {
        port: 1,
        token: "fixture".into(),
        pid: 1,
        generation: "one".into(),
        version: "1".into(),
        transport: "local".into(),
        env: String::new(),
        path: "endpoint".into(),
    };
    plan(&check, ".".into(), &Request::default(), Some(&endpoint))
}
fn args(path: &Path, s: &str) -> Vec<String> {
    build(path, s).unwrap().spec.args
}
#[test]
// effect-witness: SET-AGENTS-DEFAULT-AGENT
fn default_agent() {
    isolated("default_agent", |p| {
        for a in [Claude, Codex] {
            write(p, &format!("default_agent='{}'", a.slug()));
            assert_eq!(actions(Claude, &[Claude, Codex], vec![])[0].agent, a);
        }
    });
}
#[test]
// effect-witness: SET-AGENTS-DEFAULT-ARGS
fn defaults() {
    isolated("defaults", |p| {
        for arg in ["--verbose", "--debug"] {
            assert!(args(p, &format!("default_args=['{arg}']")).contains(&arg.to_string()));
        }
    });
}
#[test]
// effect-witness: SET-AGENTS-DEFAULT-ENV
fn env() {
    isolated("env", |p| {
        for val in ["dev", "prod"] {
            assert_eq!(
                build(p, &format!("default_env.STAGE='{val}'"))
                    .unwrap()
                    .spec
                    .env["STAGE"],
                val
            );
        }
    });
}
#[test]
// effect-witness: SET-AGENTS-LAUNCH-CHOICES
fn model() {
    isolated("model", |p| {
        for model in ["alpha", "beta"] {
            assert!(
                args(p, &format!("launch_choices.claude.model='{model}'"))
                    .contains(&model.to_string())
            );
        }
    });
}
#[test]
// effect-witness: SET-AGENTS-PER-AGENT-AVAILABILITY
fn available() {
    isolated("available", |p| {
        for on in [false, true] {
            assert_eq!(
                build(p, &format!("per_agent_availability.claude={on}")).is_ok(),
                on
            );
        }
    });
}
#[test]
// effect-witness: SET-AGENTS-PERMISSION-DEFAULT
fn permissions() {
    isolated("permissions", |p| {
        for (mode, arg) in [("ask", "default"), ("auto", "auto")] {
            assert!(args(p, &format!("permission_default='{mode}'")).contains(&arg.to_string()));
        }
    });
}
#[test]
// effect-witness: SET-AGENTS-PERMISSION-OVERRIDE
fn overrides() {
    isolated("overrides", |p| {
        for (mode, arg) in [("ask", "default"), ("auto", "auto")] {
            assert!(
                args(
                    p,
                    &format!(
                        "permission_default='accept-edits'\npermission_overrides.claude='{mode}'"
                    )
                )
                .contains(&arg.to_string())
            );
        }
    });
}
#[test]
// effect-witness: SET-AGENTS-STATUS-HOOKS
fn status_hooks() {
    isolated("status_hooks", |p| {
        for on in [false, true] {
            assert_eq!(
                build(p, &format!("status_hooks={on}"))
                    .unwrap()
                    .spec
                    .env
                    .contains_key("VIBE_HOOK_PROVIDER"),
                on
            );
        }
    });
}
#[test]
// effect-witness: SET-AGENTS-HOOK-CONSENT
fn consent() {
    isolated("consent", |p| {
        for (decision, on) in [("granted", true), ("declined", false)] {
            assert_eq!(
                build(
                    p,
                    &format!("status_hooks=true\nhook_consent.claude='{decision}'")
                )
                .unwrap()
                .spec
                .env
                .contains_key("VIBE_HOOK_PROVIDER"),
                on
            );
        }
    });
}
fn codex(p: &Path, s: &str) -> LaunchPlan {
    codex_at(p, s, Path::new("codex"))
}
fn codex_at(p: &Path, s: &str, exe: &Path) -> LaunchPlan {
    write(p, s);
    let check = Check {
        agent: Codex,
        status: Verdict::Ready,
        executable: Some(exe.into()),
        version: None,
        minimum_version: None,
        model_flag: true,
    };
    plan(&check, ".".into(), &Request::default(), None).unwrap()
}
#[test]
// effect-witness: SET-AGENTS-CLI-UPDATE-MODE
fn updates() {
    isolated("updates", |p| {
        let dir = std::env::current_dir().unwrap();
        let managed = dir
            .join("managed/bin")
            .join(format!("codex{}", std::env::consts::EXE_SUFFIX));
        std::fs::create_dir_all(managed.parent().unwrap()).unwrap();
        std::fs::write(&managed, []).unwrap();
        let user = dir.join("codex");
        std::fs::write(&user, []).unwrap();
        for mode in ["auto", "remind", "off"] {
            for path in [&managed, &user] {
                let on = mode == "auto" && path == &managed;
                let plan = codex_at(p, &format!("cli_update_mode=\"{mode}\""), path);
                assert!(
                    plan.spec
                        .args
                        .contains(&format!("check_for_update_on_startup={on}"))
                );
                assert_eq!(
                    plan.notices
                        .contains(&"Check for CLI updates between sessions"),
                    !on && mode != "off"
                );
            }
        }
    });
}
#[test]
// effect-witness: SET-AGENTS-CODEX-SHARED-SERVER-WARNING
fn warning() {
    isolated("warning", |p| {
        for on in [false, true] {
            assert_eq!(
                codex(
                    p,
                    &format!(
                        "codex_terminal_server_isolation=false\ncodex_shared_server_warning={on}"
                    )
                )
                .notices
                .iter()
                .any(|s| s.contains("Shared Codex")),
                on
            );
        }
    });
}
#[test]
// effect-witness: SET-AGENTS-AUTO-GENERATE-TAB-TITLE
fn title() {
    use vibe_agents::catalog::rename::*;
    isolated("title", |p| {
        for on in [false, true] {
            write(p, &format!("auto_generate_tab_title={on}"));
            let c = Checkout::default();
            let mut naming = Naming::allocated(None, String::new());
            assert_eq!(naming.start(0, Some("task"), true, &c, false).is_some(), on);
        }
    });
}
#[test]
// effect-witness: SET-AGENTS-HOOK-PROMPT-POLICY
fn prompt_policy() {
    use vibe_agents::hooks::installer::{Action, plan_install};
    isolated("prompt_policy", |p| {
        for (policy, on) in [("all", true), ("never", false)] {
            write(p, &format!("hook_prompt_policy='{policy}'"));
            let d = tempfile::tempdir().unwrap();
            let plan = plan_install(d.path(), d.path(), &[Claude]);
            assert_eq!(!plan.preview(Action::Install).unwrap().edits.is_empty(), on);
        }
    });
}
fn rpc(method: &str) -> serde_json::Value {
    use serde_json::json;
    use vibe_agents::{daemon::admission::Limit, runtime::bridge::Bridge};
    let d = tempfile::tempdir().unwrap();
    let mut b = Bridge::new_with_state(d.path(), "owner", Limit::resolve(None).unwrap()).unwrap();
    let project = d.path().join("project");
    std::fs::create_dir(&project).unwrap();
    b.dispatch(serde_json::from_value(json!({"id":"one","authToken":"owner","method":method,"params":{"request":"one","cwd":d.path(),"workspace":project,"env":{"HOME":d.path()}}})).unwrap())
}
#[test]
// effect-witness: SET-AGENTS-CLAUDE-AGENT-TEAMS-MODE
fn teams() {
    isolated("teams", |p| {
        write(p, "agent_teams_mode='off'");
        assert_eq!(rpc("teams.provision")["error"]["code"], "teams_disabled");
        write(p, "agent_teams_mode='in-process'");
        assert_eq!(rpc("teams.provision")["result"]["mode"], "in-process");
    });
}
#[test]
// effect-witness: SET-AGENTS-WORKSPACE-TRUST
fn trust() {
    isolated("trust", |p| {
        write(p, "workspace_trust='untrusted'");
        assert_eq!(rpc("trust.plan")["error"]["code"], "workspace_untrusted");
        write(p, "workspace_trust='ask'");
        let response = rpc("trust.plan");
        assert_eq!(response["ok"], true, "{response}");
    });
}
#[cfg(unix)]
#[test]
// effect-witness: SET-AGENTS-COMMAND-OVERRIDE
fn command() {
    use std::os::unix::fs::PermissionsExt;
    isolated("command", |p| {
        let dir = std::env::current_dir().unwrap();
        for name in ["first", "second"] {
            let exe = dir.join(name);
            std::fs::write(&exe, "#!/bin/sh\nprintf '1.2.3\\n'\n").unwrap();
            std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o700)).unwrap();
            write(p, &format!("command_override.claude='{name}'"));
            let mut search = Search::local();
            search.dirs = vec![dir.clone()];
            let check = search.check(
                &vibe_agents::launch_seam::LocalProcessExecutor,
                &dir,
                Claude,
            );
            assert_eq!(check.executable, Some(exe));
        }
    });
}
