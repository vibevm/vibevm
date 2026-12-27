#![deny(unsafe_code)]
use std::{fs, path::Path};
use vibe_agents::{
    accounts::placement::Placement,
    browser::session::chromium,
    chat::{preferences::Chat, view_bridge},
    launch_seam::terminal::TerminalPlan,
    orchestration::skills,
    remote::hosts::active_runtime,
    sessions::history::{Entry, Index, agents_at},
};

fn write(path: &Path, data: &str) {
    fs::write(path, format!("[agents]\n{data}\n")).unwrap()
}

// SET-ACCOUNTS-CLAUDE-SWITCH-RUNNING-SESSIONS
// SET-ACCOUNTS-ANTIGRAVITY-SWITCH-RUNNING-SESSIONS
#[test]
fn account_switch_restart_consent() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("settings.toml");
    for provider in ["claude", "antigravity"] {
        for (setting, no, yes) in [
            ("ask", false, true),
            ("restart", true, true),
            ("keep", false, false),
        ] {
            write(
                &p,
                &format!("accounts.{provider}_switch_running_sessions='{setting}'"),
            );
            let policy = Placement::read(&p).switch(provider);
            assert_eq!(policy.restart(false), no);
            assert_eq!(policy.restart(true), yes);
        }
    }
}
// SET-AGENTS-WINDOWS-RUNTIME-DEFAULT
// SET-ACCOUNTS-WINDOWS-LOCATION
// SET-ACCOUNTS-WINDOWS-WSL-DISTRO
#[test]
fn windows_runtime_and_account_pin() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("settings.toml");
    let installed = ["Debian".into(), "Ubuntu".into()];
    let runtime = "windows_runtime_default={kind='wsl',distro='Ubuntu'}";
    write(&p, "windows_runtime_default={kind='host'}");
    assert_eq!(
        Placement::read(&p).windows(false, &installed).unwrap(),
        None
    );
    write(&p, runtime);
    assert_eq!(
        Placement::read(&p).windows(false, &installed).unwrap(),
        Some("Ubuntu")
    );
    let resolve = || Placement::read(&p).account_home(&installed, d.path(), "/home/user");
    assert!(resolve().unwrap().to_string_lossy().contains("Ubuntu"));
    write(&p, &format!("{runtime}\naccounts.windows_location='host'"));
    assert_eq!(resolve().unwrap(), d.path());
    for name in ["Ubuntu", "Debian", "Missing"] {
        write(
            &p,
            &format!("accounts.windows_location='wsl'\naccounts.windows_wsl_distro='{name}'"),
        );
        if name == "Missing" {
            assert!(resolve().is_err())
        } else {
            assert!(resolve().unwrap().to_string_lossy().contains(name))
        }
    }
}
// SET-AGENTS-CODEX-SHARE-HISTORY
#[cfg(unix)]
#[test]
fn codex_links_only_new_homes() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("settings.toml");
    let root = d.path().canonicalize().unwrap().join("managed");
    let home = root.join("account");
    let shared = root.join(".shared-sessions");
    let foreign = d.path().join(".codex/sessions");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir(&shared).unwrap();
    fs::create_dir_all(&foreign).unwrap();
    let apply = || Placement::read(&p).codex_history(&home, &shared).unwrap();
    write(&p, "codex_share_history=false");
    assert!(!apply().exists());
    write(&p, "codex_share_history=true");
    assert_eq!(
        Placement::read(&p)
            .codex_history(&home, &foreign)
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::PermissionDenied
    );
    assert_eq!(fs::read_link(apply()).unwrap(), shared);
    write(&p, "codex_share_history=false");
    assert_eq!(fs::read_link(apply()).unwrap(), shared);
}
// SET-AGENTS-CLAUDE-SUBAGENT-NAVIGATION
#[test]
fn navigation_requires_hooks_and_plugin_permission() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("settings.toml");
    let plan = |allowed| view_bridge::configured(&p, d.path(), true, allowed);
    write(&p, "claude_subagent_navigation=true");
    let mut cmd = std::process::Command::new("claude");
    plan(true).unwrap().attach(&mut cmd);
    assert!(cmd.get_args().any(|a| a == "--plugin-dir"));
    assert!(plan(false).is_none());
    write(&p, "claude_subagent_navigation=false");
    assert!(plan(true).is_none());
    write(&p, "claude_subagent_navigation=true\nstatus_hooks=false");
    assert!(plan(true).is_none());
}
// SET-BROWSER-CHROMIUM-BINARY-PATH
#[test]
fn chromium_requires_runnable_override() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("settings.toml");
    write(&p, "");
    assert!(chromium(&p).unwrap().is_none());
    write(&p, "browser.chromium_binary_path='relative'");
    assert!(chromium(&p).is_err());
    let exe = std::env::current_exe().unwrap();
    write(
        &p,
        &format!("browser.chromium_binary_path='{}'", exe.display()),
    );
    assert_eq!(chromium(&p).unwrap().unwrap().get_program(), exe);
}
// SET-CLI-AGENT-SKILL-INSTALL
// SET-ORCHESTRATION-SKILL-INSTALL
#[test]
fn builtin_skills_are_loaded_independently() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("settings.toml");
    for (key, name) in [
        ("cli.agent_skill_install", "vibe-cli"),
        ("orchestration.skill_install", "vibe-orchestration"),
    ] {
        let mut args = vec![];
        write(&p, &format!("{key}=true"));
        skills::attach(&p, d.path(), &mut args).unwrap();
        assert_eq!(args.len(), 2);
        assert!(
            Path::new(&args[1])
                .join("skills")
                .join(name)
                .join("SKILL.md")
                .is_file()
        );
        args.clear();
        write(&p, &format!("{key}=false"));
        skills::attach(&p, d.path(), &mut args).unwrap();
        assert!(args.is_empty());
    }
}
// SET-CLI-TERMINAL-MAX-PROCESSES
// SET-CLI-TERMINAL-MEMORY-LIMITS
// SET-TERMINAL-WINDOWS-CONPTY-LIBRARY
#[test]
fn terminal_scope_and_windows_backend() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("settings.toml");
    let plan = |os| TerminalPlan::read(&p, os).unwrap();
    write(&p, "");
    for os in ["linux", "windows"] {
        assert_eq!(plan(os), TerminalPlan::default());
    }
    write(
        &p,
        "cli.terminal_max_processes=80\ncli.terminal_memory_limits='512M:0'\nterminal.windows_conpty_library='C:\\bin\\conpty.dll'",
    );
    assert_eq!(
        plan("linux").scope,
        [
            "--property=TasksMax=80",
            "--property=MemoryMax=536870912",
            "--property=MemorySwapMax=0"
        ]
    );
    assert_eq!(plan("windows").job_process_limit, Some(80));
    assert_eq!(
        plan("windows").conpty_library.as_deref(),
        Some(r"C:\bin\conpty.dll")
    );
    assert_eq!(plan("macos"), TerminalPlan::default());
    write(
        &p,
        "cli.terminal_memory_limits='255M:0'\nterminal.windows_conpty_library='relative.dll'",
    );
    for os in ["linux", "windows"] {
        assert!(TerminalPlan::read(&p, os).is_err());
    }
}
// SET-REMOTE-ACTIVE-RUNTIME-ENVIRONMENT
#[test]
fn remote_selection_migrates_only_once() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("settings.toml");
    let hosts = ["a".into(), "b".into()].into_iter().collect();
    let mut default = Some("a".into());
    active_runtime(&p, &hosts, &mut default, false).unwrap();
    assert_eq!(
        agents_at(&p).unwrap()["remote"]["active_runtime_environment"].as_str(),
        Some("a")
    );
    write(&p, "remote.active_runtime_environment='b'");
    active_runtime(&p, &hosts, &mut default, false).unwrap();
    assert_eq!(default.as_deref(), Some("b"));
    write(&p, "");
    active_runtime(&p, &hosts, &mut default, false).unwrap();
    assert_eq!(default, None);
    default = Some("a".into());
    active_runtime(&p, &hosts, &mut default, true).unwrap();
    default = None;
    active_runtime(&p, &hosts, &mut default, false).unwrap();
    assert_eq!(default.as_deref(), Some("a"));
    write(&p, "remote.active_runtime_environment='unknown'");
    assert!(active_runtime(&p, &hosts, &mut default, false).is_err());
}
// SET-GENERAL-CONFIRM-DELETE-CHAT
#[test]
fn delete_chat_history_needs_confirmation() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("settings.toml");
    let mut index = Index::open(&d.path().join("index.db"), true)
        .unwrap()
        .unwrap();
    index
        .put(Entry {
            id: "id".into(),
            title: "conversation".into(),
            ..Default::default()
        })
        .unwrap();
    let settings = || Chat::resolved(agents_at(&p).unwrap());
    write(&p, "general.confirm_delete_chat=true");
    assert_eq!(
        settings().delete_history(&mut index, "id", false).unwrap(),
        None
    );
    assert_eq!(index.search("conversation", 0).unwrap().len(), 1);
    write(&p, "general.confirm_delete_chat=false");
    assert_eq!(
        settings().delete_history(&mut index, "id", false).unwrap(),
        Some(true)
    );
    assert!(index.search("", 0).unwrap().is_empty());
}
