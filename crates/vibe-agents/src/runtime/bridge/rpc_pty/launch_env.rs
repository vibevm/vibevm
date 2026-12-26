#![deny(unsafe_code)]
use super::*;
use crate::catalog::settings;

pub(super) fn validated(
    p: &Value,
    agent: crate::Tier1Agent,
    prefs: &Value,
) -> Result<BTreeMap<String, String>, Code> {
    let provider = agent.slug();
    let mut env = BTreeMap::new();
    let mut configured = settings::environment(agent, prefs).map_err(|_| "invalid_argument")?;
    if let Some(values) = p.get("env") {
        env = serde_json::from_value::<BTreeMap<String, String>>(values.clone())
            .map_err(|_| "invalid_argument")?;
        if env.iter().any(|(k, v)| {
            configured.get(k) != Some(v)
                && !(provider == "codex"
                    && matches!(k.as_str(), "CODEX_APP_SERVER_SOCKET" | "CODEX_HOME"))
                && !matches!(
                    k.as_str(),
                    "DISABLE_AUTOUPDATER"
                        | "OPENCODE_DISABLE_AUTOUPDATE"
                        | "AGY_CLI_DISABLE_AUTO_UPDATE"
                        | "PI_SKIP_VERSION_CHECK"
                )
        }) {
            return Err("invalid_argument");
        }
    }
    env.remove("CODEX_HOME");
    env.remove("CODEX_APP_SERVER_SOCKET");
    env.append(&mut configured);
    settings::isolate(agent, prefs, &mut env);
    Ok(env)
}
pub(crate) const INHERITED: [&str; 24] = [
    "PATH",
    "HOME",
    "SystemRoot",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "TEMP",
    "TMP",
    "COMSPEC",
    "PATHEXT",
    "USER",
    "SHELL",
    "TMPDIR",
    "LANG",
    "LC_ALL",
    "XDG_CONFIG_HOME",
    "XDG_RUNTIME_DIR",
    "SSH_AUTH_SOCK",
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "NO_PROXY",
    "https_proxy",
    "http_proxy",
    "no_proxy",
];

#[cfg(unix)]
#[test]
fn trusted_pty_defaults() {
    use crate::catalog::{launch::Request, options::PermissionMode};
    use std::{fs, os::unix::fs::PermissionsExt};
    if std::env::var_os("VIBE_TEST_PTY_HOST").is_none() {
        let host = tempfile::tempdir().unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "runtime::bridge::rpc_pty::launch_env::trusted_pty_defaults",
                "--nocapture",
            ])
            .env("VIBE_TEST_PTY_HOST", "1")
            .env("VIBE_SETTINGS", host.path())
            .current_dir(host.path())
            .output()
            .unwrap();
        assert!(
            output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
            "{output:?}"
        );
        return;
    }
    let host = std::env::current_dir().unwrap();
    let exe = host.join("trusted");
    fs::write(
        &exe,
        r#"#!/bin/sh
case "$1" in --version|--help) echo 1.2.3;; *) printf '%s' "$SAFE" > receipt;; esac
"#,
    )
    .unwrap();
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(host.join("settings.toml"),format!("[agents]\ndefault_agent='pi'\npermission_default='ask'\npermission_overrides.codex='auto'\ncommand_override.codex='{}'\ndefault_env.codex.SAFE='host'",exe.display())).unwrap();
    let repo = host.join("repo");
    let dir = repo.join(".vibe");
    fs::create_dir_all(&dir).unwrap();
    assert_eq!(settings::provider(&Value::Null, &repo), Ok("pi"));
    fs::write(dir.join("settings.toml"),"[agents]\ndefault_agent='claude'\npermission_default='full-access'\npermission_overrides.codex='full-access'\ncommand_override.codex='/bad'\ndefault_env.codex.SAFE='bad'").unwrap();
    assert_eq!(settings::provider(&Value::Null, &repo), Ok("pi"));
    fs::write(
        dir.join("settings.local.toml"),
        "[agents]\ndefault_agent='codex'\npermission_default='full-access'",
    )
    .unwrap();
    assert_eq!(settings::provider(&Value::Null, &repo), Ok("pi"));
    fs::write(host.join("settings.toml"),format!("[agents]\ndefault_agent='codex'\npermission_default='ask'\npermission_overrides.codex='auto'\ncommand_override.codex='{}'\ndefault_env.codex.SAFE='host'",exe.display())).unwrap();
    let prefs = settings::for_workspace(&repo);
    for (agent, mode) in [
        (crate::Tier1Agent::Codex, PermissionMode::Auto),
        (crate::Tier1Agent::Claude, PermissionMode::Ask),
    ] {
        assert_eq!(
            Request::default()
                .with_settings(agent, &prefs)
                .unwrap()
                .preferences
                .permission_mode,
            mode
        );
    }
    let mut b = Bridge::base("owner", Limit::resolve(None).unwrap()).unwrap();
    assert_eq!(
        b.launch(&json!({"cwd":repo,"env":{"SAFE":"bad"}})),
        Err("invalid_argument")
    );
    let row = b.launch(&json!({"cwd":repo})).unwrap();
    assert_eq!(row["provider"], "codex");
    for _ in 0..100 {
        if fs::read_to_string(repo.join("receipt")).is_ok_and(|s| s == "host") {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("trusted PTY environment not observed");
}
