#![deny(unsafe_code)]
//! Foreground commands run only after rat-salsa has restored the terminal.
use super::file_edit_session::history;
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::*;
use std::process::Command;
#[path = "external_diff.rs"]
pub(super) mod external_diff;

pub(super) enum ForegroundRequest {
    ExternalDiff(external_diff::ExternalDiffRequest),
    Login(tg::actions::PendingAction),
    #[allow(
        dead_code,
        reason = "The Files receiver supplies the selected editor path in VFS-04"
    )]
    Editor(PathBuf),
    EditorAt(PathBuf, usize),
    Subshell(PathBuf),
    Agent(PathBuf),
    NewSession(PathBuf, Vec<String>),
}
impl ForegroundRequest {
    pub fn run(self, app: &mut WorkspaceApp) -> Result<()> {
        let line = if let Self::EditorAt(_, n) = &self {
            Some(*n)
        } else {
            None
        };
        let sink = app.history_sink.as_ref();
        match self {
            Self::ExternalDiff(request) => {
                match request.run(sink) {
                    Ok(external_diff::ExternalDiffOutcome::Completed {
                        reloaded_right: Some(_),
                    }) => app.reload_external_diff(),
                    Ok(_) => {}
                    Err(err) => app.external_error = Some(err.into()),
                }
                Ok(())
            }
            Self::Login(action) => {
                tg::executor::execute(&action, &app.root, app.offline).map(|_| ())
            }
            Self::NewSession(path, args) => run_command(
                Command::new(std::env::current_exe()?)
                    .current_dir(path)
                    .args(args),
            ),
            Self::Agent(path) => {
                let ctx = crate::output::Context::from_flags(
                    false,
                    false,
                    None,
                    false,
                    crate::cli::AgentModeArg::Auto,
                );
                history::shell(sink, &path, "agent", || {
                    let exit = crate::commands::wt::agent::run_picker(
                        &ctx,
                        &path,
                        &vibe_wt::WtEnv::from_process(),
                        app.offline,
                    )?;
                    anyhow::ensure!(exit == 0, "agent exited with status {exit}");
                    Ok(())
                })
            }
            Self::Subshell(dir) => {
                let (var, default) = if cfg!(windows) {
                    ("COMSPEC", "cmd.exe")
                } else {
                    ("SHELL", "/bin/sh")
                };
                let mut cmd = Command::new(program_setting(&[var], default));
                cmd.current_dir(&dir);
                history::shell(sink, &dir, "subshell", || run_command(&mut cmd))
            }
            Self::Editor(path) | Self::EditorAt(path, _) => {
                let value = program_setting(
                    &["VISUAL", "EDITOR"],
                    if cfg!(windows) { "notepad" } else { "vi" },
                );
                let words = editor_words(
                    value
                        .to_str()
                        .ok_or_else(|| anyhow::anyhow!("invalid editor setting"))?,
                )?;
                let (exe, args) = words
                    .split_first()
                    .ok_or_else(|| anyhow::anyhow!("empty editor setting"))?;
                let mut cmd = Command::new(exe);
                cmd.args(args);
                if let Some(n) = line
                    && matches!(
                        std::path::Path::new(exe)
                            .file_stem()
                            .and_then(|s| s.to_str()),
                        Some("vi" | "vim" | "nvim" | "hx" | "nano" | "emacs" | "kak")
                    )
                {
                    cmd.arg(format!("+{n}"));
                }
                history::editor(sink, &path, || {
                    if !path.try_exists()? {
                        file_edit_session::parent(&path)?;
                        std::fs::File::create_new(&path)?;
                    }
                    cmd.arg(&path);
                    run_command(&mut cmd)
                })
            }
        }
    }
}
fn run_command(cmd: &mut Command) -> Result<()> {
    anyhow::ensure!(cmd.status()?.success(), "foreground command failed");
    Ok(())
}

fn program_setting(names: &[&str], default: &str) -> std::ffi::OsString {
    names
        .iter()
        .filter_map(std::env::var_os)
        .find(|s| !s.is_empty())
        .unwrap_or_else(|| default.into())
}

pub(super) fn editor_words(s: &str) -> Result<Vec<String>> {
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
