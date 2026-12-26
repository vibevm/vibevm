#![deny(unsafe_code)]

use std::path::{Path, PathBuf};
use toml::{Table, Value as V};

pub(super) fn directory(cwd: &Path) -> Option<PathBuf> {
    for root in cwd.ancestors() {
        for name in [".vibe", ".vibevm"] {
            let dir = root.join(name);
            match dir.symlink_metadata() {
                Ok(meta) => return meta.is_dir().then_some(dir),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => return None,
            }
        }
        if root.join(".git").exists() {
            break;
        }
    }
    None
}

pub(super) fn overlay_launch(host: &mut Table, layer: &Table) {
    if let Some(value @ V::Boolean(_)) = layer.get("codex_shared_server_warning") {
        host.insert("codex_shared_server_warning".into(), value.clone());
    }
    if let Some(V::Table(agents)) = layer.get("launch_choices")
        && agents.values().all(|options| {
            options.as_table().is_some_and(|choices| {
                choices.iter().all(|(key, value)| {
                    !key.starts_with("permission")
                        && !matches!(
                            key.as_str(),
                            "command_override"
                                | "default_args"
                                | "default_env"
                                | "workspace_trust"
                                | "status_hooks"
                                | "cli_update_mode"
                                | "codex_terminal_server_isolation"
                                | "per_agent_availability"
                                | "session_history"
                        )
                        && matches!(value, V::String(_) | V::Boolean(_) | V::Integer(_))
                })
            })
        })
    {
        host.insert("launch_choices".into(), V::Table(agents.clone()));
    }
}

#[test]
fn history_checkout_prefers_current_layers_and_rejects_unsafe_choices() {
    use std::fs;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join(".vibe");
    fs::create_dir(&dir).unwrap();
    fs::create_dir(tmp.path().join(".vibevm")).unwrap();
    fs::write(
        dir.join("settings.toml"),
        "[agents]\ncodex_shared_server_warning=true\nlaunch_choices.codex.model='alpha'",
    )
    .unwrap();
    for invalid in [
        "command_override='bad'",
        "permission_mode='allow'",
        "model=[]",
    ] {
        fs::write(
            dir.join("settings.local.toml"),
            format!("[agents]\ncodex_shared_server_warning=false\nlaunch_choices.codex.{invalid}"),
        )
        .unwrap();
        let t = super::resolve(Table::new(), Some(&tmp.path().join("nested")));
        assert_eq!(t["codex_shared_server_warning"].as_bool(), Some(false));
        assert_eq!(
            t["launch_choices"]["codex"]["model"].as_str(),
            Some("alpha")
        );
    }
}

#[cfg(unix)]
#[test]
fn history_checkout_symlink_blocks_legacy_fallback() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir(tmp.path().join(".vibevm")).unwrap();
    std::os::unix::fs::symlink("missing", tmp.path().join(".vibe")).unwrap();
    assert!(directory(tmp.path()).is_none());
}

pub(super) fn allowed(section: &str, key: &str, value: &V, local: bool) -> bool {
    match (section, key) {
        ("general", "confirm_remove_phone") if local => value.is_bool(),
        ("attention", "notify") => value.as_table().is_some_and(|flags| {
            flags.iter().all(|(k, v)| {
                matches!(
                    k.as_str(),
                    "asking" | "review" | "shell-bell" | "shell_bell"
                ) && v.is_bool()
            })
        }),
        ("attention", "enabled" | "muted_workspaces")
        | (
            "browser",
            "localhost_worktree_labels"
            | "link_routing"
            | "link_routing_background"
            | "link_routing_modifier_inverts",
        )
        | (
            "chat",
            "composer_markdown"
            | "prompt_suggestions"
            | "queue_follow_ups"
            | "ci_result_lines"
            | "composer_details"
            | "inline_visuals"
            | "mark_new_messages"
            | "opened_pull_requests"
            | "resume_on_restart"
            | "scroll_to_latest_on_send"
            | "turn_diff_summary",
        ) => value.is_bool(),
        ("attention", "muted_hosts") => value.as_array().is_some_and(|a| a.iter().all(V::is_str)),
        ("attention", "call_outside_set") => {
            matches!(value.as_str(), Some("always" | "never" | "failures"))
        }
        ("chat", "width") => matches!(value.as_str(), Some("comfortable" | "wide" | "full")),
        ("chat", "send_shortcut") => {
            matches!(value.as_str(), Some("enter" | "mod-enter" | "shift-enter"))
        }
        ("chat", "per_agent_surface") => value.as_table().is_some_and(|t| {
            t.values()
                .all(|v| matches!(v.as_str(), Some("chat" | "terminal")))
        }),
        ("chat", "remembered_session_options") => value.is_table(),
        ("browser", "default_search_engine") => matches!(
            value.as_str(),
            Some("google" | "duckduckgo" | "bing" | "kagi")
        ),
        ("browser", "home_page") => value
            .as_str()
            .is_some_and(|s| s.is_empty() || s.starts_with("https://") || s.starts_with("http://")),
        ("browser", "link_placement") => matches!(value.as_str(), Some("split" | "tab")),
        ("browser", "terminal_url_middle_click") => {
            matches!(value.as_str(), Some("open" | "actions" | "none"))
        }
        ("browser", "default_zoom") => value
            .as_float()
            .or_else(|| value.as_integer().map(|n| n as f64))
            .is_some_and(|n| (-7.0..=9.0).contains(&n)),
        // Personal, not shared: a committed file cannot seed event triggers.
        ("automations", "event_triggers") if local => value.as_array().is_some_and(|a| {
            a.iter().all(|v| {
                ["event", "trigger", "name"]
                    .iter()
                    .any(|k| v.get(*k).is_some_and(V::is_str))
            })
        }),
        _ => false,
    }
}

#[test]
fn shared_and_personal_checkout_boundaries() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join(".vibe");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(
        dir.join("settings.toml"),
        r#"[agents]
chat.width="wide"
chat.turn_diff_summary=false
attention.muted_workspaces=true
automations.event_triggers=[{event="git.push"}]
"#,
    )
    .unwrap();
    let resolve = || super::resolve(Table::new(), Some(tmp.path()));
    assert!(!resolve().contains_key("automations"));
    std::fs::write(
        dir.join("settings.local.toml"),
        r#"[agents]
chat.width="full"
chat.auto_name=false
browser.chromium_binary_path="bad"
browser.default_search_engine="kagi"
browser.localhost_worktree_labels=true
automations.event_triggers=[{event="ci.failed"}]
"#,
    )
    .unwrap();
    let t = resolve();
    assert_eq!(t["chat"]["width"].as_str(), Some("full"));
    assert_eq!(t["chat"]["turn_diff_summary"].as_bool(), Some(false));
    assert!(t["chat"].get("auto_name").is_none());
    assert_eq!(t["attention"]["muted_workspaces"].as_bool(), Some(true));
    assert!(t["browser"].get("chromium_binary_path").is_none());
    assert_eq!(t["browser"]["default_search_engine"].as_str(), Some("kagi"));
    assert_eq!(
        t["automations"]["event_triggers"][0]["event"].as_str(),
        Some("ci.failed")
    );
}

pub(super) fn merge_notify(attention: &mut Table, value: &V) {
    let mut flags = match attention.remove("notify") {
        Some(V::Table(t)) => t,
        Some(V::Array(events)) => ["asking", "review", "failed", "shell-bell"]
            .into_iter()
            .map(|k| {
                (
                    k.to_owned(),
                    V::Boolean(events.iter().any(|e| e.as_str() == Some(k))),
                )
            })
            .collect(),
        _ => Table::new(),
    };
    for (name, flag) in value.as_table().unwrap() {
        flags.insert(name.replace('_', "-"), flag.clone());
    }
    attention.insert("notify".into(), V::Table(flags));
}

#[test]
fn layered_notifications_reach_service() {
    if std::env::var_os("VIBE_TEST_LAYERED_NOTIFY").is_some() {
        let flags = &super::global_agents().unwrap()["attention"]["notify"];
        assert_eq!(flags["asking"].as_bool(), Some(false));
        assert_eq!(flags["review"].as_bool(), Some(false));
        assert_eq!(flags["shell-bell"].as_bool(), Some(true));
        let service = crate::AgentsService::held("state".into(), []).unwrap();
        service.bell(&"shell".into());
        std::thread::sleep(std::time::Duration::from_millis(300));
        service.poll_bell("shell", "terminal");
        assert_eq!(service.deliveries().unwrap().len(), 1);
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    for (file, flags) in [
        ("host/settings.toml", "review=false\nasking=true"),
        (".vibe/settings.toml", "shell_bell=true"),
        (".vibe/settings.local.toml", "asking=false"),
    ] {
        let path = tmp.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, format!("[agents.attention.notify]\n{flags}")).unwrap();
    }
    assert!(
        std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "sessions::history::checkout::layered_notifications_reach_service"
            ])
            .current_dir(tmp.path())
            .env("VIBE_SETTINGS", tmp.path().join("host"))
            .env("VIBE_TEST_LAYERED_NOTIFY", "1")
            .status()
            .unwrap()
            .success()
    );
    assert!(tmp.path().join("state/host.lock").exists());
}
