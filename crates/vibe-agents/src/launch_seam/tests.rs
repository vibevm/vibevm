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
            .apply(&mut s);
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
    assert_eq!(s.program, "systemd-run");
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
