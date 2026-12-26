#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A07-catalog-and-launch#launch"
);
use super::{launch::*, options::*, preflight::*, rename::*, source::*};
use crate::{
    Tier1Agent::{self as Agent, *},
    launch_seam::PromptChannel,
};
use PermissionMode::{AcceptEdits, Ask, Auto, FullAccess};
fn check(agent: Agent) -> Check {
    Check {
        agent,
        status: Verdict::Ready,
        executable: Some(agent.slug().into()),
        version: None,
        minimum_version: None,
        model_flag: true,
    }
}
fn build(agent: Agent, r: &Request) -> LaunchPlan {
    plan(&check(agent), ".".into(), r, None).unwrap()
}
fn options(agent: Agent) -> Catalog {
    Catalog::new(&check(agent), Default::default())
}
fn strings(s: &str) -> Vec<String> {
    s.split_whitespace().map(str::to_string).collect()
}
#[test]
fn own_keeps_provider_permissions() {
    let mut r = Request::default();
    r.preferences.permission_mode = serde_json::from_str(r#""own""#).unwrap();
    assert_eq!(r.preferences.permission_mode, PermissionMode::Default);
    for agent in Agent::ALL {
        let args = build(agent, &r).spec.args;
        let expected: &[&str] = match agent {
            Codex => &["-c", "check_for_update_on_startup=false"],
            _ => &[],
        };
        assert_eq!(args, expected, "{agent:?}");
    }
}
#[test]
fn approval_catalog() {
    for (a, modes) in [
        (Claude, vec![Ask, AcceptEdits, Auto, FullAccess]),
        (Qwen, vec![Ask, AcceptEdits, Auto, FullAccess]),
        (Agy, vec![Ask, AcceptEdits, Auto, FullAccess]),
        (Hermes, vec![Ask, AcceptEdits, FullAccess]),
        (OpenCode, vec![Ask, FullAccess]),
        (Codex, vec![Ask, Auto, FullAccess]),
    ] {
        assert_eq!(options(a).permissions, Some(modes))
    }
    assert_eq!(options(Pi).permissions, None);
    assert_eq!(options(Codex).effective(AcceptEdits), Ask);
    assert_eq!(options(Hermes).effective(Auto), Ask)
}
#[test]
fn isolated_model_errors() {
    let rows = discover(&[check(Claude), check(Codex)], Default::default(), |a| {
        if a == Claude {
            Err("signed out".into())
        } else {
            Ok(vec![Model {
                id: "test".into(),
                ..Default::default()
            }])
        }
    });
    assert!(rows[0].unavailable.is_some());
    assert_eq!(rows[1].models[0].id, "test")
}
#[test]
fn team_projection_is_reversible() {
    let mut r = Request::default();
    r.preferences.permission_mode = FullAccess;
    assert!(
        build(Claude, &r)
            .spec
            .args
            .contains(&"--dangerously-skip-permissions".into())
    );
    r.policy.full_access_restricted = true;
    let p = build(Claude, &r);
    assert_eq!(p.spec.args, ["--permission-mode", "default"]);
    assert!(
        p.notices
            .iter()
            .any(|n| n.contains("restricted by team policy")
                && n.contains("ограничено политикой команды"))
    );
    assert_eq!(r.preferences.permission_mode, FullAccess);
    assert!(
        !Catalog::new(&check(Claude), r.policy)
            .permissions
            .unwrap()
            .contains(&FullAccess)
    );
    r.preferences.permission_mode = Auto;
    assert_eq!(build(Claude, &r).spec.args, ["--permission-mode", "auto"])
}
#[test]
fn validation() {
    for (a, id, level, good) in [
        (Codex, "gpt-5.6-luna", "ultra", false),
        (Codex, "unlisted", "persistent", true),
        (OpenCode, "x/y#high", "low", false),
        (Pi, "bad", "low", false),
        (Pi, "x/y", "low", true),
    ] {
        let p = Preferences {
            model: Some(id.into()),
            effort: Some(level.into()),
            ..Default::default()
        };
        assert_eq!(options(a).validate(&p, false).is_ok(), good)
    }
    let mut r = Request {
        prompt: Some(" ".into()),
        ..Default::default()
    };
    assert!(plan(&check(Claude), ".".into(), &r, None).is_err());
    r.prompt = None;
    r.preferences.effort = Some("low".into());
    assert!(plan(&check(Codex), ".".into(), &r, None).is_err())
}
#[test]
fn switch_and_pin() {
    let mut p = Preferences {
        model: Some("sample".into()),
        effort: Some("xhigh".into()),
        ..Default::default()
    };
    for (a, want) in [(Agy, "medium"), (Pi, "high")] {
        let mut c = options(a);
        c.models.push(Model {
            id: "sample".into(),
            efforts: strings("low medium high"),
            default_effort: Some("medium".into()),
            ..Default::default()
        });
        assert_eq!(c.restore(&p).effort.as_deref(), Some(want))
    }
    p.model = Some("family-high".into());
    assert_eq!(
        options(Agy).validate(&p, false).unwrap().model.unwrap(),
        "family"
    );
    p.model = Some("gateway:high".into());
    assert_eq!(
        options(Agy).validate(&p, false).unwrap().model.unwrap(),
        "gateway:high"
    );
    let mut r = Request::default();
    r.preferences.model = Some("gpt-5.6-luna".into());
    let args = build(Codex, &r).spec.args;
    assert!(args.contains(&"service_tier=\"default\"".into()));
    assert!(args.contains(&"model_reasoning_effort=\"medium\"".into()));
    r.user_args = strings("-c service_tier=fast -c model_reasoning_effort=high");
    assert!(
        !build(Codex, &r)
            .spec
            .args
            .contains(&"service_tier=\"default\"".into())
    )
}
fn session() -> Resume {
    Resume {
        session_key: "session_id".into(),
        session_id: "parent".into(),
        owner_verified: true,
        ..Default::default()
    }
}
#[test]
fn resume_fork() {
    let mut r = Request {
        resume: Some(session()),
        fork: true,
        user_args: strings("-r old --continue"),
        ..Default::default()
    };
    let p = build(Claude, &r);
    assert_eq!(p.spec.args, ["--resume", "parent", "--fork-session"]);
    assert_eq!(p.fork_parent_session_id.unwrap(), "parent");
    r.user_args.clear();
    assert_eq!(build(Codex, &r).spec.args.last().unwrap(), "parent");
    for a in [Qwen, Hermes, Agy, Pi, OpenCode] {
        assert!(plan(&check(a), ".".into(), &r, None).is_err())
    }
    r.fork = false;
    assert_eq!(
        build(Codex, &r).spec.args,
        [
            "-c",
            "check_for_update_on_startup=false",
            "resume",
            "parent"
        ]
    );
    assert_eq!(build(OpenCode, &r).spec.args, ["--session", "parent"]);
    assert_eq!(build(Qwen, &r).spec.args, ["--resume", "parent"]);
    r.resume.as_mut().unwrap().cwd = Some(if cfg!(windows) { "/tmp" } else { "C:\\repo" }.into());
    assert!(plan(&check(Claude), ".".into(), &r, None).is_err())
}
#[test]
fn permission_carriers() {
    let mut r = Request::default();
    r.preferences.permission_mode = Auto;
    for (a, input) in [
        (Agy, "-mode plan"),
        (Codex, "-sread-only"),
        (Codex, "-c sandbox_mode=read-only"),
        (Codex, "--config=approval_policy=never"),
    ] {
        r.user_args = strings(input);
        let args = build(a, &r).spec.args;
        assert!(args.starts_with(&r.user_args));
        assert!(!args.contains(&"--approve-for-me".into()));
        assert!(!args.contains(&"--mode".into()))
    }
    r.user_args = strings("--model test");
    assert_eq!(
        build(Agy, &r).spec.args,
        ["--model", "test", "--mode", "auto"]
    )
}
#[test]
fn root_and_policy_filter_only_options() {
    let mut r = Request {
        is_root: true,
        user_args: strings(
            "--plugin-dir /tmp/x --dangerously-skip-permissions --model opus -- --dangerously-skip-permissions",
        ),
        ..Default::default()
    };
    let args = build(Claude, &r).spec.args;
    assert_eq!(
        args,
        [
            "--plugin-dir",
            "/tmp/x",
            "--model",
            "opus",
            "--",
            "--dangerously-skip-permissions"
        ]
    );
    r.user_args = strings("--add-dir /a --dangerously-skip-permissions fix");
    assert_eq!(build(Claude, &r).spec.args, r.user_args);
    r.user_args.clear();
    let mut s = session();
    s.recorded_args = strings("-a never -s danger-full-access");
    r.resume = Some(s);
    r.policy.full_access_restricted = true;
    let args = build(Codex, &r).spec.args;
    assert!(args.starts_with(&strings("-a never -s read-only")))
}
#[test]
fn pi_separates_only_dash_leading_prompts() {
    let mut r = Request::default();
    let baseline = build(Pi, &r).spec.args;
    r.prompt = Some("normal text".into());
    assert_eq!(build(Pi, &r).spec.args, baseline);
    let qwen = build(Qwen, &r).spec.args;
    let mut escaped = baseline;
    escaped.push("--".into());
    for prompt in ["--help", "-p foo", "  --help"] {
        r.prompt = Some(prompt.into());
        assert_eq!(build(Qwen, &r).spec.args, qwen);
        for args in [vec![], strings("--")] {
            r.user_args = args;
            let spec = build(Pi, &r).spec;
            assert_eq!(spec.args, escaped);
            assert!(
                matches!(spec.prompt, PromptChannel::Argument { flag: None, text } if text == prompt)
            );
        }
        r.user_args.clear();
    }
}
#[test]
fn explicit_delivery() {
    let mut r = Request {
        prompt: Some("--help".into()),
        ..Default::default()
    };
    for a in Agent::ALL {
        let p = build(a, &r);
        assert!(matches!(p.spec.prompt, PromptChannel::Argument { .. }));
        if matches!(a, Claude | Codex) {
            assert_eq!(p.spec.args.last().unwrap(), "--")
        }
        assert!(!render_cli_command(&p).contains(&p.spec.launch_token))
    }
    r.stdin = true;
    assert!(matches!(
        build(Codex, &r).spec.prompt,
        PromptChannel::Stdin(_)
    ));
    r.shell = Shell::Cmd;
    r.prompt = Some("a\nb".into());
    assert!(plan(&check(Claude), ".".into(), &r, None).is_err())
}
#[test]
fn quoting_and_env() {
    assert_eq!(quote("a'b", Shell::Posix), "'a'\"'\"'b'");
    assert_eq!(quote("a\n\t$", Shell::PowerShell), "\"a`n`t`$\"");
    assert!(quote("%", Shell::Cmd).contains("^%"));
    let mut env = std::collections::BTreeMap::new();
    for k in [
        "VIBE_GITEA_TOKEN",
        "CLAUDECODE",
        &format!("{}_{}", "CODEX", "THREAD_ID"),
        "codex_session_id",
    ] {
        env.insert(k.into(), "secret".into());
    }
    env.insert("__COMPAT_LAYER".into(), "DetectorsX Keep".into());
    let result = environment(Claude, env, &Default::default());
    assert_eq!(result.len(), 2);
    assert_eq!(result["__COMPAT_LAYER"], "Keep")
}
#[test]
fn action_targets() {
    let rows = actions(
        Claude,
        &Agent::ALL,
        vec![("quick".into(), Pi, Request::default())],
    );
    assert_eq!(rows.len(), 9);
    assert!(rows[1..].iter().all(|a| a.binding.is_none()));
    assert_eq!(rows[0].agent, Claude);
    assert_eq!(rows[0].request.source, Source::CurrentWorktree)
}
#[test]
fn query_branches() {
    let busy = ["feat/busy".into()].into();
    let fetch = |n| {
        assert_eq!(n, 11);
        strings("refs/heads/feat/busy refs/remotes/origin/feat/busy refs/heads/feat/free")
    };
    assert_eq!(branches("", &busy, 10, fetch).len(), 2);
    assert!(branches("feat/busy", &busy, 10, fetch).is_empty());
    assert_eq!(
        branches("feat/new", &busy, 10, fetch),
        [Choice::Create("feat/new".into())]
    );
    assert!(!hold_results("abcde1", "a"));
    assert_eq!(provider("https://example.test/browse/ABC-1"), Some("jira"));
    let mut draft = Draft::default();
    assert!(!draft.dirty(false));
    draft.setup = true;
    assert!(draft.dirty(false))
}
#[test]
fn base_resolution() {
    for remotes in ["upstream\nfork", "origin\norigin/sub", "origin"] {
        let b = base("sub/main", |args| {
            Ok(match args[0] {
                "remote" => Some(remotes.into()),
                "show-ref" if args[3].starts_with("refs/remotes") => Some(String::new()),
                _ => None,
            })
        });
        assert_eq!(b.is_ok(), remotes == "origin")
    }
    let mut fetched = false;
    let b = base("develop", |args| {
        match args[0] {
            "fetch" => fetched = true,
            "remote" => return Ok(Some("origin".into())),
            "rev-parse" if fetched => return Ok(Some("tag".into())),
            _ => (),
        }
        Ok(None)
    });
    assert_eq!(b.unwrap(), "develop")
}
#[test]
fn explicit_remote_is_verified_and_fetched_only_when_missing() {
    for (present, fetched_ref) in [(true, true), (false, true), (false, false)] {
        let mut fetched = false;
        let result = base("upstream/main", |args| {
            Ok(match args {
                ["remote"] => Some("upstream\n".into()),
                ["fetch", "upstream"] => {
                    fetched = true;
                    Some(String::new())
                }
                [
                    "show-ref",
                    "--verify",
                    "--quiet",
                    "refs/remotes/upstream/main",
                ] if present || fetched && fetched_ref => Some(String::new()),
                _ => None,
            })
        });
        assert_eq!(fetched, !present);
        assert_eq!(result.is_ok(), present || fetched_ref);
        if result.is_ok() {
            assert_eq!(result.unwrap(), "refs/remotes/upstream/main");
        }
    }
    assert!(
        base("upstream/main", |args| match args[0] {
            "remote" => Ok(Some("upstream".into())),
            "fetch" => Err("offline".into()),
            _ => Ok(None),
        })
        .unwrap_err()
        .contains("offline")
    );
}
#[test]
fn missing_local_and_ambiguous_remote_have_actionable_errors() {
    for (remotes, expected) in [("", "no remotes"), ("fork\nupstream", "fork/main")] {
        let result = base("main", |args| {
            Ok(if args[0] == "remote" {
                Some(remotes.into())
            } else {
                None
            })
        });
        assert!(result.unwrap_err().contains(expected));
    }
}
#[test]
fn first_words() {
    for (text, prefix, want) in [
        (
            "Fix OAuth token refresh flow",
            "",
            "fix-oauth-token-refresh",
        ),
        ("jose/añadir-búsqueda", "josé", "anadir-busqueda"),
        ("alice-feat-fix-login", "alice/feat", "fix-login"),
        ("feat", "feat", ""),
        ("feature-login", "feat", "feature-login"),
        ("Größe ändern", "", "grosse-andern"),
    ] {
        assert_eq!(slug(text, prefix), want)
    }
    assert!(
        BranchNameSource::default()
            .generate("a", |_, _| panic!())
            .is_ok()
    )
}
fn checkout() -> (Naming, Checkout) {
    let c = Checkout {
        branch: Some("allocated".into()),
        title: "allocated".into(),
        ..Default::default()
    };
    (Naming::allocated(c.branch.clone(), c.title.clone()), c)
}
#[test]
fn non_clobber() {
    let (mut state, mut c) = checkout();
    assert!(state.start(0, None, true, &c, false).is_none());
    assert!(state.start(0, Some(" "), true, &c, false).is_none());
    let t = state.start(0, Some("fix"), true, &c, false).unwrap();
    assert!(state.start(0, Some("fix"), true, &c, false).is_none());
    c.branch = Some("manual".into());
    assert_eq!(
        state.finish(&t, 0, true, &c, "fix", "", |_| panic!()),
        Outcome::Deferred
    );
    assert!(state.start(0, Some("fix"), true, &c, false).is_none());
    assert!(!state.auto_named);
    let (mut state, mut c) = checkout();
    c.published = true;
    assert!(state.start(0, Some("fix"), true, &c, false).is_none())
}
#[test]
fn collision() {
    for custom in [true, false] {
        let (mut s, mut c) = checkout();
        if custom {
            c.title = "Auth Sprint".into()
        }
        c.refs.insert("fix-login".into());
        let t = s.start(0, Some("fix"), true, &c, false).unwrap();
        assert_eq!(
            s.finish(&t, 0, true, &c, "fix login", "", |a| {
                assert_eq!(a, ["branch", "-m", "--", "allocated", "fix-login-2"]);
                Ok(())
            }),
            Outcome::Renamed("fix-login-2".into())
        );
        assert_eq!(s.title, if custom { "Auth Sprint" } else { "Fix login 2" })
    }
}
#[test]
fn fencing_backoff() {
    let (mut s, c) = checkout();
    for delay in [30000, 120000, 1800000] {
        let t = s.start(0, Some("fix"), true, &c, true).unwrap();
        s.fail(&t, 0, Failure::Transient("timeout".into()));
        let next = s.start(0, None, true, &c, true).unwrap();
        s.fail(&next, 0, Failure::Detached);
        assert_eq!(s.fail(&t, 10000, Failure::Detached), Outcome::Stale);
        assert!(!s.ready(delay - 1));
        assert!(s.ready(delay))
    }
}
#[test]
fn persistent_dismiss() {
    let (mut s, c) = checkout();
    let t = s.start(0, None, true, &c, true).unwrap();
    s.dismiss();
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("name");
    s.save(&path).unwrap();
    let mut saved = Naming::load(&path).unwrap();
    assert!(!saved.ready(100));
    assert_eq!(
        saved.fail(&t, 0, Failure::Transient("late".into())),
        Outcome::Stale
    );
    assert!(saved.error.is_none());
    assert!(
        retry_context(None, 0, |args, _| {
            assert!(args.contains(&"core.quotePath=false"));
            Some("文件.txt".into())
        })
        .unwrap()
        .contains("文件")
    )
}

#[test]
fn codex_managed_plan() {
    if std::env::var_os("VIBE_TEST_CODEX_HOME").is_none() {
        let host = tempfile::tempdir().unwrap();
        std::fs::write(
            host.path().join("settings.toml"),
            "agents.accounts.active_codex='work'",
        )
        .unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "catalog::tests::codex_managed_plan",
                "--nocapture",
            ])
            .env("VIBE_TEST_CODEX_HOME", "1")
            .env("VIBE_SETTINGS", host.path())
            .env("VIBE_AGENTS_STATE_DIR", host.path())
            .current_dir(host.path())
            .output()
            .unwrap();
        assert!(
            output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
            "{output:?}"
        );
        return;
    }
    let env = build(Codex, &Request::default()).spec.env;
    let home = std::path::Path::new(&env["CODEX_HOME"]);
    assert!(home.ends_with("accounts/codex/work") && home.is_dir());
    assert!(env.contains_key("CODEX_APP_SERVER_SOCKET"));
}
