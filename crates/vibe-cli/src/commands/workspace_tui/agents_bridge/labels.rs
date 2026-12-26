#![deny(unsafe_code)]
use super::*;
use vibe_agents::AgentStatusRecord;
pub(super) type Names = std::collections::BTreeMap<SetMember, (String, String)>;
pub(super) fn names(p: &Pult) -> Names {
    p.stage
        .sessions
        .keys()
        .map(|id| (id.clone(), (p.stage.title(id).into(), p.stage.worktree(id))))
        .collect()
}
pub(super) fn identity_placement(r: &AgentStatusRecord) -> Placement {
    Placement {
        tab: r.owner.id.0.clone(),
        created_ms: r.state_started_ms,
        ..Default::default()
    }
}
pub(super) fn placement(r: &AgentStatusRecord, names: &Names) -> Placement {
    let (title, branch) = names.get(&SetMember::agent(r)).cloned().unwrap_or_else(|| {
        (
            r.owner.provider.map_or("—", |p| p.display_name()).into(),
            agents_stage::tree_label(std::path::Path::new(&r.owner.workspace.worktree_id)),
        )
    });
    Placement {
        title: if branch.is_empty() {
            title
        } else {
            format!("{title} · {branch}")
        },
        branch,
        ..identity_placement(r)
    }
}
#[test]
fn arrows() {
    let mut b = Buffer::empty(Rect::new(0, 0, 20, 1));
    b.set_string(
        0,
        0,
        "Кол. 5→3 · A ← B ↑ ↓",
        ratatui_core::style::Style::default(),
    );
    ascii_chrome(&mut b);
    assert_eq!(
        b.content
            .iter()
            .map(|c| c.symbol())
            .collect::<String>()
            .trim(),
        "Кол. 5>3 - A < B ^ v"
    );
}
#[test]
fn named_placement() {
    let mut app = WorkspaceApp::new(Screen::Agents, None, std::env::temp_dir(), None, true);
    let r = &mut app.roster;
    let mut engine = vibe_agents::StatusEngine::default();
    engine.register(
        vibe_agents::PaneOwner {
            id: "a".repeat(64).into(),
            workspace: vibe_agents::WorkspaceRef {
                host: "local".into(),
                worktree_id: "main".into(),
            },
            provider: None,
            pid: None,
            session_id: None,
            launch_token: "test".into(),
            structured: false,
            local: true,
        },
        1,
    );
    r.snapshot = engine.snapshot();
    r.pult.stage.sync(&r.snapshot.rows);
    r.pult.stage.sessions.values_mut().next().unwrap().title = "Build".into();
    let p = placement(&r.snapshot.rows[0], &names(&r.pult));
    assert_eq!((p.title, p.branch), ("Build · main".into(), "main".into()));
}

#[test]
fn text_and_hints() {
    for (lang, keys) in [(UiLang::Ru, "Вверх/Вниз"), (UiLang::En, "Up/Down")] {
        assert_eq!(display_text("Tab →", true, lang), "Tab >");
        assert_eq!(display_text("← → ↑ ↓", true, lang), "< > ^ v");
        assert_eq!(
            display_text(lang.tr("Up/Down", "Вверх/Вниз"), true, lang),
            keys
        );
    }
}

#[test]
fn waiting_detail_formats_permissions_questions_and_never_leaks_json() {
    let cases = [
        (
            r#"{"approval":{"tool":"Read","summary":"src/main.rs"}}"#,
            "Просит разрешение: Read src/main.rs",
            "Asks permission: Read src/main.rs",
        ),
        (
            r#"{"approval":{"tool":"Bash","command":"cargo test --offline"}}"#,
            "Просит разрешение: Bash cargo test --offline",
            "Asks permission: Bash cargo test --offline",
        ),
        (
            r#"{"tool":"Edit","file_path":"crates/lib.rs"}"#,
            "Просит разрешение: Edit crates/lib.rs",
            "Asks permission: Edit crates/lib.rs",
        ),
        (
            r#"{"approval":{"tool":"Read","summary":null}}"#,
            "Просит разрешение: Read",
            "Asks permission: Read",
        ),
        (
            "{\"questions\":[{\"question\":\"Какую ветку выбрать?\\nПодробности ниже\"}]}",
            "Задаёт вопрос: Какую ветку выбрать?",
            "Asks a question: Какую ветку выбрать?",
        ),
        (
            "{\"question\":\"Which target?\\nSecond line\\nThird line\"}",
            "Задаёт вопрос: Which target?",
            "Asks a question: Which target?",
        ),
    ];
    for (raw, ru, en) in cases {
        assert_eq!(format_agent_detail(raw, UiLang::Ru), ru, "{raw}");
        assert_eq!(format_agent_detail(raw, UiLang::En), en, "{raw}");
    }
    for unexpected in [
        r#"{"unexpected":123,"nested":{"flag":true}}"#,
        r#"{}"#,
        r#"{"reason":"Rate limit reached","code":429}"#,
        r#"{"approval":{"tool":"Read","s…"#,
        "Error: {\"code\":500,\"details\":{\"ok\":false}}",
    ] {
        for lang in [UiLang::Ru, UiLang::En] {
            let out = format_agent_detail(unexpected, lang);
            assert!(!out.trim().is_empty(), "{unexpected}");
            assert!(
                !out.contains('{') && !out.contains('}'),
                "leaked JSON in {lang:?}: {out}"
            );
        }
    }
}

#[test]
fn ctrl_and_alt_enter_launch_modes() -> anyhow::Result<()> {
    use crate::commands::agents::runtime::{request, root};
    use std::{
        fs, thread,
        time::{Duration, Instant},
    };
    if std::env::var_os("VIBE_BRIDGE_LAUNCH_CHILD").is_none() {
        let tmp = tempfile::tempdir()?;
        let home = tmp.path();
        let bin = home.join("b");
        let state = home.join("s");
        let settings = home.join("v");
        let project = home.join("p");
        for dir in [&bin, &settings, &project] {
            fs::create_dir_all(dir)?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let cli = bin.join("claude");
            fs::write(
                &cli,
                "#!/bin/sh\nif [ \"$1\" = \"--version\" ] || [ \"$1\" = \"--help\" ]; then\n  echo \"claude 99.0.0\"\n  exit 0\nfi\nsleep 30\n",
            )?;
            fs::set_permissions(&cli, fs::Permissions::from_mode(0o755))?;
        }
        #[cfg(windows)]
        {
            let sys = PathBuf::from(
                std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()),
            );
            fs::copy(sys.join("System32\\cmd.exe"), bin.join("claude.exe"))?;
        }
        let sep = if cfg!(windows) { ";" } else { ":" };
        let sys_path = std::env::var("PATH").unwrap_or_default();
        let status = std::process::Command::new(std::env::current_exe()?)
            .args(["ctrl_and_alt_enter_launch_modes", "--nocapture"])
            .env("VIBE_BRIDGE_LAUNCH_CHILD", home)
            .env("VIBE_AGENTS_STATE_DIR", &state)
            .env("VIBE_SETTINGS", &settings)
            .env("HOME", home)
            .env("USERPROFILE", home)
            .env("PATH", format!("{}{sep}{sys_path}", bin.display()))
            .status()?;
        anyhow::ensure!(status.success(), "isolated launch child failed");
        return Ok(());
    }
    let home = PathBuf::from(std::env::var_os("VIBE_BRIDGE_LAUNCH_CHILD").unwrap());
    let dir = root()?;
    let daemon_dir = dir.clone();
    let daemon = thread::spawn(move || vibe_agents::runtime::local::serve(&daemon_dir, None));
    let start = Instant::now();
    while request("service.health", serde_json::json!({})).is_err() {
        if daemon.is_finished() {
            daemon.join().expect("daemon thread")?;
            anyhow::bail!("daemon exited before becoming healthy");
        }
        anyhow::ensure!(start.elapsed() < Duration::from_secs(8), "daemon timed out");
        thread::sleep(Duration::from_millis(30));
    }
    let run = std::panic::catch_unwind(|| -> anyhow::Result<()> {
        let mut app = WorkspaceApp::new(Screen::Agents, None, home.join("p"), None, true);
        let launch = |app: &mut WorkspaceApp, modifier| {
            app.open_new_agent(0);
            let dialog = app.roster.pult.new_dialog.as_mut().expect("new dialog");
            dialog.task = "Review build".into();
            for (code, m) in [(K::Tab, M::NONE), (K::Left, M::NONE), (K::Enter, modifier)] {
                app.agent_input(KeyEvent::new(code, m), true);
            }
        };
        launch(&mut app, M::CONTROL);
        assert!(app.roster.pult.consent.is_some());
        assert!(app.roster.snapshot.rows.is_empty());
        // Move off Cancel, approve the hook plan, then dismiss the installation report.
        for code in [K::Tab, K::Enter, K::Esc] {
            app.agent_input(KeyEvent::new(code, M::NONE), true);
        }
        assert!(app.roster.pult.consent.is_none());
        assert!(
            !app.roster.pult.stage.agent,
            "Ctrl+Enter must remain in Desk mode"
        );
        assert!(app.roster.pult.stage.layout.current().is_some());
        assert_eq!(app.roster.snapshot.rows.len(), 1);

        launch(&mut app, M::ALT);
        assert!(app.roster.pult.consent.is_none());
        assert!(
            app.roster.pult.stage.agent,
            "Alt+Enter must land in Agent mode"
        );
        assert_eq!(app.roster.snapshot.rows.len(), 2);
        Ok(())
    });
    if let Ok(rows) = request("pty.roster", serde_json::json!({}))
        && let Some(list) = rows.as_array()
    {
        let ids: Vec<_> = list.iter().filter_map(|r| r["id"].as_str()).collect();
        if !ids.is_empty() {
            let _ = request(
                "pty.terminate",
                serde_json::json!({"ids": ids, "confirmed": true}),
            );
        }
    }
    let _ = request("service.shutdown", serde_json::json!({}));
    daemon.join().expect("daemon thread")?;
    match run {
        Ok(res) => res,
        Err(payload) => std::panic::resume_unwind(payload),
    }
}
