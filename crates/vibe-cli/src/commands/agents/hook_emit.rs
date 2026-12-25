#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-106-vibevm-agentic#surfaces");
use std::{env, io};
use vibe_agents::{
    Tier1Agent,
    hooks::win_hook::{Environment, run_with_identity},
};

// Native hooks must not wait on project discovery, settings or telemetry.
pub fn early() -> bool {
    let mut args = env::args_os().skip(1);
    if args.next().as_deref() != Some("agents".as_ref())
        || args.next().as_deref() != Some("hook-emit".as_ref())
    {
        return false;
    }
    let remaining: Vec<_> = args.collect();
    if !should_handle_early(&remaining) {
        return false;
    }
    let mut args = remaining.into_iter();
    let provider = args
        .next()
        .unwrap_or_default()
        .into_string()
        .unwrap_or_default();
    emit(
        provider,
        args.next().map(|v| v.into_string().unwrap_or_default()),
    );
    true
}
pub fn emit(provider: String, payload: Option<String>) {
    let mut vars = Environment::new();
    for key in [
        "VIBE_PANE_KEY",
        "VIBE_TAB_ID",
        "VIBE_LAUNCH_TOKEN",
        "VIBE_AGENT_LAUNCH",
        "VIBE_AGENT_PANE",
        "VIBE_AGENT_HOOK_PORT",
        "VIBE_AGENT_HOOK_TOKEN",
        "VIBE_AGENT_HOOK_ENDPOINT",
        "VIBE_HOOK_EVENT",
        "VIBE_ENV",
        "VIBE_VERSION",
        "VIBE_WORKTREE_ID",
        "CLAUDE_CODE_ENTRYPOINT",
        "CLAUDE_JOB_DIR",
        "GROK_HOOK_EVENT",
        "DEVIN_PROJECT_DIR",
    ] {
        if let Ok(value) = env::var(key) {
            vars.insert(key.into(), value);
        }
    }
    let p = Tier1Agent::from_app(&provider);
    vars.insert("VIBE_HOOK_PROVIDER".into(), provider);
    let input: Box<dyn io::Read + Send> = match (p, payload) {
        (Some(Tier1Agent::Codex), Some(json)) => Box::new(io::Cursor::new(json.into_bytes())),
        _ => Box::new(io::stdin()),
    };
    run_with_identity(input, io::stdout(), &vars, || super::process_id::probe(p?));
}

fn should_handle_early(args: &[std::ffi::OsString]) -> bool {
    args.first()
        .is_some_and(|p| !p.as_encoded_bytes().starts_with(b"-"))
        && !args
            .iter()
            .any(|arg| matches!(arg.to_str(), Some("-h" | "--help" | "-V" | "--version")))
}

#[test]
fn hook_emit_defers_options_to_clap() {
    let handles = |args: &[&str]| {
        should_handle_early(
            &args
                .iter()
                .map(std::ffi::OsString::from)
                .collect::<Vec<_>>(),
        )
    };
    assert!(!handles(&[]));
    assert!(!handles(&["--unknown"]));
    for flag in ["-h", "--help", "-V", "--version"] {
        assert!(!handles(&[flag]));
        assert!(!handles(&["claude", flag]));
    }
    assert!(handles(&["claude"]));
    assert!(handles(&["codex", "{}"]));
}
