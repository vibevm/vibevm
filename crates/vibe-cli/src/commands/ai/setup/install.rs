//! Optional agent package installation in attended `vibe ai setup`; each
//! selected package goes through the ordinary `vibe install -g` in a child.
use anyhow::Result;
use vibe_core::cancellation::CancellationToken;

/// Agents offered for installation and their full canonical package coordinates.
const AGENTS: [(&str, &str); 6] = [
    ("pi", "org.vibevm.pi/pi"),
    ("qwen", "org.vibevm.qwen/qwen-code"),
    ("codex", "org.vibevm.codex/codex"),
    ("opencode", "org.vibevm.opencode/opencode"),
    ("hermes", "org.vibevm.hermes/hermes"),
    ("claude", "org.vibevm.claude/claude-code"),
];

/// Ask (default No), then install each selected package that is not yet
/// installed. One agent's outcome never stops the others.
pub(super) fn offer(cancel: &CancellationToken) -> Result<()> {
    if !crate::output::prompts::confirm("Install AI agent packages now?", false)? {
        return Ok(());
    }
    let names: Vec<&str> = AGENTS.iter().map(|(name, _)| *name).collect();
    let choices = crate::output::prompts::named(&names);
    let Some(selected) = crate::output::prompts::choose_many(
        "Select agent packages to install",
        &choices,
        &[false; 6],
    )?
    else {
        return Ok(());
    };
    let settings = crate::commands::app::global::settings_root()?;
    let exe = std::env::current_exe()?;
    for index in selected {
        let (agent, package) = AGENTS[index];
        let prefix = format!("{package}@");
        let present = || {
            crate::commands::app::global::installed_keys(&settings)
                .iter()
                .any(|key| key.starts_with(&prefix))
        };
        let outcome = if present() {
            "already-installed"
        } else {
            cancel.checkpoint()?;
            let ran = std::process::Command::new(&exe)
                .args(["install", "-g", package])
                .status()
                .is_ok_and(|status| status.success());
            match (ran, present()) {
                (true, true) => "installed",
                (true, false) => "not-installed",
                (false, _) => "failed",
            }
        };
        println!("Agent package {agent}: {outcome}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::AGENTS;

    #[test]
    fn agent_packages_use_full_canonical_coordinates() {
        assert_eq!(
            AGENTS,
            [
                ("pi", "org.vibevm.pi/pi"),
                ("qwen", "org.vibevm.qwen/qwen-code"),
                ("codex", "org.vibevm.codex/codex"),
                ("opencode", "org.vibevm.opencode/opencode"),
                ("hermes", "org.vibevm.hermes/hermes"),
                ("claude", "org.vibevm.claude/claude-code"),
            ]
        );
    }
}
