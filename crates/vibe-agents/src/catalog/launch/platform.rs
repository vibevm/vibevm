#![deny(unsafe_code)]
use crate::{
    Tier1Agent,
    accounts::placement::{Placement, distributions},
    launch_seam::LaunchSpec,
};
use std::path::PathBuf;

/// Resolve the target against the host inventory. Do not probe WSL for native launches.
pub fn target<'a>(
    placement: &Placement,
    agent: Tier1Agent,
    windows: bool,
    installed: &'a [String],
) -> Result<Option<&'a str>, &'static str> {
    if !windows {
        return Ok(None);
    }
    let accounts = matches!(
        agent,
        Tier1Agent::Claude | Tier1Agent::Codex | Tier1Agent::Agy
    );
    placement
        .windows(accounts, installed)
        .map_err(|_| "unavailable_distribution")
}

pub(super) fn prepare(
    placement: &Placement,
    agent: Tier1Agent,
    spec: &mut LaunchSpec,
) -> Result<(), &'static str> {
    if target(placement, agent, cfg!(windows), &[]).is_ok() {
        return Ok(());
    }
    let installed = distributions()?;
    let Some(name) = target(placement, agent, true, &installed)? else {
        return Ok(());
    };
    let system = std::env::var_os("SYSTEMROOT")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or("system_root")?;
    let launcher = system.join("System32").join("wsl.exe");
    // Never pass a Windows executable path as a guest command, or silently
    // replace a configured command override with another binary.
    let stem = std::path::Path::new(&spec.program)
        .file_stem()
        .and_then(|n| n.to_str())
        .ok_or("invalid executable path")?;
    if !stem.eq_ignore_ascii_case(agent.slug()) {
        return Err("unsupported_wsl_override");
    }
    spec.program = launcher.to_str().ok_or("system_root")?.into();
    spec.args.splice(
        0..0,
        [
            "--distribution".into(),
            name.into(),
            "--exec".into(),
            agent.slug().into(),
        ],
    );
    if spec.env.contains_key("CODEX_HOME") {
        spec.env.insert("WSLENV".into(), "CODEX_HOME/p".into());
    }
    Ok(())
}
