#![deny(unsafe_code)]
use super::{Checked, Value, json, wsl_vm::Discovery};
use crate::{
    catalog::settings::global,
    desktop_auto::{Error, emulator},
    remote::Refusal,
};
use std::{env, path::PathBuf};

// Only picker choices may come from tracked settings.
fn overlay(prefs: &mut Value, workspace: &std::path::Path, section: &str) {
    let Ok(cwd) = workspace.canonicalize() else {
        return;
    };
    if !cwd.is_dir() {
        return;
    }
    for root in cwd.ancestors() {
        for name in [".vibe", ".vibevm"] {
            let dir = root.join(name);
            match dir.symlink_metadata() {
                Ok(m) if m.is_dir() => (),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                _ => return,
            }
            for name in ["settings.toml", "settings.local.toml"] {
                let file = dir.join(name);
                if file.symlink_metadata().is_ok_and(|m| m.is_file())
                    && let Some(layer) = crate::sessions::history::agents_at(&file)
                    && let Some(values) = layer.get(section).and_then(toml::Value::as_table)
                {
                    let local = name == "settings.local.toml";
                    for (key, value) in values {
                        let allowed = match (section, key.as_str()) {
                            ("mobile", "emulator_device_picker" | "emulator_default_device") => {
                                value.is_str()
                            }
                            ("mobile", "emulator_android_sdk_path") => local && value.is_str(),
                            ("mobile", "emulator_enabled") | ("wsl", "hosts_enabled") => {
                                local && value.is_bool()
                            }
                            _ => false,
                        };
                        if allowed && (prefs[section].is_null() || prefs[section].is_object()) {
                            prefs[section][key] = json!(value);
                        }
                    }
                }
            }
            return;
        }
        if root.join(".git").exists() {
            return;
        }
    }
}

// The owner runs the inventory and supplies its stdout for selection. Neither
// stage boots a device or accepts executable paths from the request.
pub(super) fn emulator(p: &Value) -> Checked<Value> {
    let mut prefs = global();
    if let Some(workspace) = p["workspace"].as_str() {
        overlay(&mut prefs, workspace.as_ref(), "mobile");
    }
    let roots = ["ANDROID_HOME", "ANDROID_SDK_ROOT"]
        .into_iter()
        .filter_map(env::var_os)
        .map(PathBuf::from)
        .chain(env::var_os("HOME").map(|home| {
            PathBuf::from(home).join(if cfg!(target_os = "macos") {
                "Library/Android/sdk"
            } else {
                "Android/Sdk"
            })
        }))
        .chain(env::var_os("LOCALAPPDATA").map(|dir| PathBuf::from(dir).join("Android/Sdk")));
    let plan = emulator::inventory(&prefs, roots, String::new()).map_err(|e| match e {
        Error::Disabled => "disabled",
        Error::Unsupported => "sdk_unavailable",
        _ => "invalid_sdk",
    })?;
    let avds = p["avds"].as_str().unwrap_or_default();
    let selected =
        emulator::select(&prefs, avds, p["recent"].as_str()).map_err(|_| "invalid_picker")?;
    Ok(json!({"program":plan.program,"args":plan.args,"selected":selected}))
}

pub(super) fn wsl(workspace: Option<&str>) -> Checked<Value> {
    let mut prefs = global();
    if let Some(root) = workspace {
        overlay(&mut prefs, root.as_ref(), "wsl");
    }
    let mut discovery = Discovery::default();
    // Evaluate both preference gates before doing any registry I/O.
    let mut plan = discovery.startup(&prefs, cfg!(windows), None, PathBuf::new());
    if matches!(plan, Err(Refusal::Unverified)) {
        let system = env::var_os("SYSTEMROOT")
            .map(PathBuf::from)
            .filter(|root| root.is_absolute())
            .ok_or("system_root")?
            .join("System32");
        let installed = std::process::Command::new(system.join("reg.exe"))
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Lxss",
            ])
            .output()
            .map_err(|_| "registry")?
            .status
            .success();
        plan = discovery.startup(&prefs, cfg!(windows), Some(installed), system);
    }
    match plan {
        Ok(None) => Ok(json!({"status":"disabled"})),
        Err(Refusal::Offline) => Ok(json!({"status":"offline"})),
        Ok(Some(spec)) => Ok(json!({"status":"ready","program":spec.program,"args":spec.args})),
        Err(_) => Err("unavailable"),
    }
}
