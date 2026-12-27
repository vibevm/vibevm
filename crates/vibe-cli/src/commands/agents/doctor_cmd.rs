#![deny(unsafe_code)]
use super::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};
#[derive(Debug, clap::Args)]
pub struct Options {
    #[arg(long)]
    run_setup: bool,
    #[arg(long, requires = "run_setup")]
    approved_hash: Option<String>,
}
fn recipe(path: &Path) -> Result<toml::Table> {
    if path.try_exists()? {
        Ok(fs::read_to_string(path)?.parse()?)
    } else {
        Ok(Default::default())
    }
}
pub fn setup(root: &Path, approval: Option<&str>, hint: &str) -> Result<String> {
    let a = recipe(&root.join(".vibe/agents/workspace.toml"))?;
    let b = recipe(&root.join(".vwt.toml"))?;
    for k in a.keys() {
        ensure!(
            !b.contains_key(k),
            "duplicate key {k} in .vibe/agents/workspace.toml and .vwt.toml"
        )
    }
    let setup = a
        .get("setup")
        .or_else(|| b.get("setup"))
        .context("missing setup script")?;
    let script = setup
        .as_str()
        .or_else(|| setup.get("script")?.as_str())
        .filter(|s| !s.trim().is_empty())
        .context("expected setup script text")?;
    let hash = format!("{:x}", Sha256::digest(script.as_bytes()));
    if approval.map(|h| h.strip_prefix("sha256:").unwrap_or(h)) != Some(&hash) {
        return Err(crate::exit_code::ScriptTrustRequired {
            script_hash: hash.clone(),
            apply_hint: format!("{hint} --approved-hash {hash}"),
            message: format!("Script trust required; review setup text before approving {hash}"),
        }
        .into());
    }
    Ok(script.to_owned())
}
pub fn execute(root: &Path, script: &str) -> Result<()> {
    #[cfg(unix)]
    let (exe, arg) = ("/bin/sh", "-c");
    #[cfg(windows)]
    let (exe, arg) = ("cmd.exe", "/C");
    let result = std::process::Command::new(exe)
        .current_dir(root)
        .args([arg, script])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .status()?;
    ensure!(result.success(), "setup failed: {result}");
    Ok(())
}
pub fn run(o: Options) -> Result<Value> {
    let mut report = runtime::doctor()?;
    let dir = state_dir()?;
    let exe = if cfg!(windows) { "vibe.exe" } else { "vibe" };
    let found = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .map(|p| p.join(exe))
        .find(|p| p.is_file());
    report["path"] = json!({"reachable":found.is_some(),"executable":found});
    report["wsl"] = if let Ok(name) = std::env::var("WSL_DISTRO_NAME") {
        let config = std::fs::read_to_string("/etc/wsl.conf").ok();
        json!({"status":"running","distro":name,"wake":false,"path_reachable":found.is_some(),"append_windows_path":config.and_then(|s|s.lines().find_map(|line|{let(k,v)=line.split_once('=')?;k.trim().eq_ignore_ascii_case("appendWindowsPath").then(||v.trim().to_owned())}))})
    } else {
        json!({"status":if cfg!(windows){"unverified"}else{"not-wsl"},"wake":false})
    };
    let mut lines = vec![];
    for name in [
        "mcp-listener.json",
        "mcp-server.json",
        "secrets.json",
        "secrets-state.json",
    ] {
        let file = dir.join(name);
        if !file
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() < 65536)
        {
            continue;
        }
        let v: Value = serde_json::from_slice(&fs::read(file)?)?;
        if name.starts_with("mcp")
            && let Some(port) = v["port"].as_u64().filter(|n| (1..=65535).contains(n))
            && v["host"].as_str().is_none_or(|h| h == "127.0.0.1")
        {
            lines.push(json!({"en":format!("MCP server: listening on 127.0.0.1:{port} · token required"),"ru":format!("MCP-сервер: слушает 127.0.0.1:{port} · нужен токен")}));
        }
        if name.starts_with("secrets")
            && matches!(
                v["backend"].as_str(),
                Some("file" | "file_key" | "key_file")
            )
        {
            lines.push(json!({"en":"Secrets are kept in a file protected only by file permissions: this host has no system keyring.","ru":"Секреты хранятся в файле, защищённом только правами доступа: системного хранилища ключей на этом хосте нет."}))
        }
    }
    report["health_lines"] = json!(lines);
    if o.run_setup {
        ensure!(surface::session()?.is_none(), "forbidden");
        let cwd = std::env::current_dir()?;
        let root = cwd
            .ancestors()
            .find(|p| {
                p.join(".git").exists()
                    || p.join(".vibe/agents/workspace.toml").exists()
                    || p.join(".vwt.toml").exists()
            })
            .unwrap_or(&cwd);
        let script = setup(
            root,
            o.approved_hash.as_deref(),
            "vibe agents doctor --run-setup",
        )?;
        execute(root, &script)?;
        report["setup"] = json!("completed");
    }
    Ok(report)
}
