#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A03-launch-seam#executor");
use super::*;
fn request() -> LaunchSpec {
    LaunchSpec {
        program: "/bin/sh".into(),
        args: vec![],
        cwd: std::env::temp_dir(),
        host_target: "local".into(),
        launch_token: "token".into(),
        env: BTreeMap::new(),
        policy: EnvPolicy::Clear,
        prompt: PromptChannel::None,
        stdio: StdioMode::Pipes,
    }
}
#[test]
fn stub() {
    let mut h = StubProcessExecutor {
        running: true,
        ..Default::default()
    }
    .spawn(request())
    .unwrap();
    assert!(h.alive().unwrap());
    assert_eq!(h.launch_token(), "token");
    h.resize(20, 40).unwrap();
    h.kill().unwrap();
    assert_eq!(h.wait().unwrap().signal, Some(9))
}
#[test]
fn rejects_remote() {
    let mut s = request();
    s.host_target = "remote".into();
    assert!(matches!(
        LocalProcessExecutor.spawn(s),
        Err(LaunchError::Unsupported)
    ))
}
#[cfg(unix)]
#[test]
fn explicit_channels() {
    for stdin in [true, false] {
        let mut s = request();
        s.args=vec!["-c".into(),r#"if [ "$#" = 0 ]; then read -r data; else data=$1; fi; printf '%s:%s:%s' "$data" "$VIBE_AGENT_LAUNCH_TOKEN" "${HOME-unset}""#.into(),"test".into()];
        s.prompt = if stdin {
            PromptChannel::Stdin(b"$x y\n".to_vec())
        } else {
            PromptChannel::Argument {
                flag: None,
                text: "$x y".into(),
            }
        };
        let mut h = LocalProcessExecutor.spawn(s).unwrap();
        let mut out = String::new();
        h.take_stdout().unwrap().read_to_string(&mut out).unwrap();
        assert!(h.take_stdout().is_none());
        assert_eq!(out, "$x y:token:unset");
        assert_eq!(h.wait().unwrap().code, Some(0));
        assert!(!h.alive().unwrap())
    }
}

// SET-CLI-TERMINAL-MAX-PROCESSES / SET-CLI-TERMINAL-MEMORY-LIMITS / SET-TERMINAL-WINDOWS-CONPTY-LIBRARY
#[test]
fn terminal_plan_applies_to_spec() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("settings.toml");
    let launch = |os| {
        let mut s = request();
        s.args.push("argument".into());
        terminal::TerminalPlan::read(&path, os)
            .unwrap()
            .apply_with(&mut s, |_, _| Some("/usr/bin/systemd-run"));
        s
    };
    std::fs::write(&path, "").unwrap();
    assert_eq!(launch("linux").program, "/bin/sh");
    assert!(launch("windows").env.is_empty());
    std::fs::write(
        &path,
        r#"[agents]
cli.terminal_max_processes=88
cli.terminal_memory_limits="1G:256M"
terminal.windows_conpty_library='D:\host\conpty.dll'"#,
    )
    .unwrap();
    let s = launch("linux");
    assert_eq!(s.program, "/usr/bin/systemd-run");
    assert!(s.args.iter().any(|a| a == "--expand-environment=no"));
    let mut plain = request();
    plain.args.push("$HOME".into());
    terminal::TerminalPlan::read(&path, "linux")
        .unwrap()
        .apply_with(&mut plain, |tasks, memory| {
            assert!(tasks && memory);
            None
        });
    assert_eq!(plain.program, "/bin/sh");
    assert_eq!(plain.args, ["$HOME"]);
    assert!(
        s.args
            .ends_with(&["--".into(), "/bin/sh".into(), "argument".into()])
    );
    assert!(
        s.args
            .iter()
            .any(|a| a == "--property=MemorySwapMax=268435456")
    );
    let s = launch("windows");
    assert_eq!(s.env["VIBE_WINDOWS_CONPTY_LIBRARY"], r"D:\host\conpty.dll");
    assert_eq!(s.env["VIBE_TERMINAL_MAX_PROCESSES"], "88");
}

#[test]
fn terminal_zero_disables_process_ceiling_only() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    std::fs::write(
        &path,
        "[agents.cli]\nterminal_max_processes=0\nterminal_memory_limits='1G'",
    )
    .unwrap();
    let linux = terminal::TerminalPlan::read(&path, "linux").unwrap();
    assert_eq!(linux.scope.len(), 2);
    assert!(
        linux
            .scope
            .iter()
            .all(|arg| arg.starts_with("--property=Memory"))
    );
    assert_eq!(
        terminal::TerminalPlan::read(&path, "windows")
            .unwrap()
            .job_process_limit,
        None
    );
}
