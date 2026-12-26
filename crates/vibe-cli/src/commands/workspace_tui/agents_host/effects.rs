#![deny(unsafe_code)]
use super::super::agents_stage::{Stage, settings::Settings};
use super::*;

pub(in super::super) fn shell(
    s: &Settings,
    client: &str,
    cwd: &std::path::Path,
    windows: bool,
    pwsh_installed: impl FnOnce() -> bool,
) -> Value {
    let provider = if windows {
        match s.windows.as_str() {
            "pwsh" => "pwsh.exe",
            "wsl" | "wsl.exe" => "wsl.exe",
            "cmd" | "cmd.exe" => "cmd.exe",
            "bash" | "bash.exe" => "bash.exe",
            _ => match s.powershell.as_str() {
                "5" | "powershell.exe" | "powershell" => "powershell.exe",
                "7" | "pwsh.exe" | "pwsh" => "pwsh.exe",
                _ if pwsh_installed() => "pwsh.exe",
                _ => "powershell.exe",
            },
        }
    } else {
        match s.shell.as_str() {
            "" | "default" => "shell",
            other => other,
        }
    };
    let args = if windows { vec![] } else { s.shell_arguments() };
    let mut request = json!({"provider":provider,"client":client,"cwd":cwd,"args":args});
    if s.history {
        let env = vibe_agents::runtime::bridge::Bridge::history_env(provider, cwd);
        if !env.is_empty() {
            request["env"] = json!(env);
        }
    }
    request
}

pub(super) fn due(s: &Settings, idle_ms: u64) -> bool {
    (1..=1440).contains(&s.sleep) && idle_ms >= s.sleep as u64 * 60_000
}
pub(super) fn park_idle(
    st: &mut Stage,
    rows: &[vibe_agents::AgentStatusRecord],
    live: &BTreeSet<Id>,
    human: &BTreeMap<String, Instant>,
) {
    if st.settings.sleep == 0 {
        return;
    }
    let now = std::time::UNIX_EPOCH
        .elapsed()
        .unwrap_or_default()
        .as_millis() as u64;
    for row in rows {
        let id = Id::agent(row);
        let Some(session) = st.sessions.get_mut(&id) else {
            continue;
        };
        let idle = now.saturating_sub(row.received_ms.max(row.state_started_ms));
        if !live.contains(&id)
            || !session.hosted
            || !session.local
            || session.shell
            || session.sleeping
            || session.ended
            || session.queued
            || !session.queue.is_empty()
            || session.delivery_pending
            || session.running.is_some()
            || session.session_id.is_empty()
            || row.base_state != vibe_agents::BaseState::Done
            || row.restored_unconfirmed
            || row.resume_retired == Some(true)
            || row.received_ms == 0
            || !due(&st.settings, idle)
            || st.layout.view.slots.values().any(|slot| slot == &id)
            || human
                .get(&row.owner.id.0)
                .is_some_and(|t| !due(&st.settings, t.elapsed().as_millis() as u64))
        {
            continue;
        }
        let params = json!({
            "id":row.owner.id.0, "verifiedLocator":session.session_id,
            "completed":true, "idleSince":row.received_ms
        });
        if request("terminal.park", params).is_ok() {
            session.sleeping = true;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn open(s: &Settings, windows: bool) -> Value {
        shell(s, "test", std::path::Path::new("."), windows, || false)
    }
    #[test]
    fn shell_args_preserve_argument_boundaries() {
        let mut s = Settings::default();
        assert_eq!(open(&s, false)["args"], json!(["-l"]));
        s.args = "-l\nwith spaces".into();
        assert_eq!(open(&s, false)["args"], json!(["-l", "with spaces"]));
    }
    #[test]
    fn windows_shell_choice() {
        let mut s = Settings::default();
        assert_eq!(open(&s, true)["provider"], "powershell.exe");
        s.windows = "cmd.exe".into();
        assert_eq!(open(&s, true)["provider"], "cmd.exe");
    }
    #[test]
    fn powershell_version_choice() {
        let mut s = Settings::default();
        assert_eq!(open(&s, true)["provider"], "powershell.exe");
        s.powershell = "pwsh.exe".into();
        assert_eq!(open(&s, true)["provider"], "pwsh.exe");
    }
    #[test]
    fn idle_sleep_requires_enabled_timeout() {
        let mut s = Settings::default();
        assert!(!due(&s, 60000));
        s.sleep = 1;
        assert!(!due(&s, 59999));
        assert!(due(&s, 60000));
    }
}
