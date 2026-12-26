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
