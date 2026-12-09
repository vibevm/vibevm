//! Foreground commands run only after rat-salsa has restored the terminal.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::*;
use std::process::Command;
pub(super) enum ForegroundRequest {
    Login(tg::actions::PendingAction),
    #[allow(
        dead_code,
        reason = "The Files receiver supplies the selected editor path in VFS-04"
    )]
    Editor(PathBuf),
    Agent(PathBuf),
}
impl ForegroundRequest {
    pub fn run(self, app: &WorkspaceApp) -> Result<()> {
        let mut cmd = match self {
            Self::Login(action) => {
                return tg::executor::execute(&action, &app.root, app.offline).map(|_| ());
            }
            Self::Agent(path) => {
                let ctx = crate::output::Context::from_flags(
                    false,
                    false,
                    None,
                    false,
                    crate::cli::AgentModeArg::Auto,
                );
                let exit = crate::commands::wt::agent::run_picker(
                    &ctx,
                    &path,
                    &vibe_wt::WtEnv::from_process(),
                    app.offline,
                )?;
                anyhow::ensure!(exit == 0, "agent exited with status {exit}");
                return Ok(());
            }
            Self::Editor(path) => {
                let value = ["VISUAL", "EDITOR"]
                    .iter()
                    .filter_map(std::env::var_os)
                    .find(|s| !s.is_empty())
                    .unwrap_or_else(|| {
                        if cfg!(windows) {
                            "notepad".into()
                        } else {
                            "vi".into()
                        }
                    });
                let words = editor_words(
                    value
                        .to_str()
                        .ok_or_else(|| anyhow::anyhow!("invalid editor setting"))?,
                )?;
                let (exe, args) = words
                    .split_first()
                    .ok_or_else(|| anyhow::anyhow!("empty editor setting"))?;
                let mut cmd = Command::new(exe);
                cmd.args(args).arg(path);
                cmd
            }
        };
        anyhow::ensure!(cmd.status()?.success(), "foreground command failed");
        Ok(())
    }
}

fn editor_words(s: &str) -> Result<Vec<String>> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let chars = s.chars();
    let mut started = false;
    for c in chars {
        if matches!(c, '\"' | '\'') && quote.is_none() {
            quote = Some(c);
            started = true
        } else if quote == Some(c) {
            quote = None
        } else if c.is_whitespace() && quote.is_none() {
            if started {
                words.push(std::mem::take(&mut word));
                started = false
            }
        } else {
            word.push(c);
            started = true
        }
    }
    anyhow::ensure!(quote.is_none(), "unclosed editor quote");
    if started {
        words.push(word)
    }
    Ok(words)
}
