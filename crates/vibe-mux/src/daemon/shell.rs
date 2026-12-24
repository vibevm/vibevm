#![deny(unsafe_code)]
use super::history::{private, publish};
use sha2::{Digest, Sha256};
use std::{
    io,
    path::{Path, PathBuf},
    process::Command,
};
const BASH: &str = r#"unset VIBE_SHELL_FEATURES
if [[ -r "$HOME/.bashrc" ]]; then source "$HOME/.bashrc"; fi
HISTFILE="$VIBE_HISTORY"
bind 'set enable-bracketed-paste on'
"#;
const ZENV: &str = r#"unset VIBE_SHELL_FEATURES
if [[ -n "$VIBE_ORIGINAL_ZDOTDIR" ]]; then export ZDOTDIR="$VIBE_ORIGINAL_ZDOTDIR"; else unset ZDOTDIR; fi
if [[ -r "${ZDOTDIR:-$HOME}/.zshenv" ]]; then source "${ZDOTDIR:-$HOME}/.zshenv"; fi
typeset -g _vibe_dir="${ZDOTDIR:-$HOME}"
ZDOTDIR="$VIBE_SHIM"
"#;
const ZRC: &str = r#"ZDOTDIR="$_vibe_dir"
if [[ -r "$ZDOTDIR/.zshrc" ]]; then source "$ZDOTDIR/.zshrc"; fi
HISTFILE="$VIBE_HISTORY"
"#;
#[derive(Clone, Copy)]
pub enum Shell {
    Bash,
    Zsh,
    Fish,
    Pwsh,
    Cmd,
}
pub fn teardown(process: &str) -> String {
    close_prompt(process, true)
}
pub fn close_prompt(process: &str, ru: bool) -> String {
    let name: String = process
        .chars()
        .filter(|c| !c.is_control())
        .take(128)
        .collect();
    if ru {
        format!("В терминале идёт работа: {name} · 1 Остановить · 3 Отмена")
    } else {
        format!("Command running in terminal: {name} · 1 Stop · 3 Cancel")
    }
}
/// Build with an explicit environment, not the long-lived service's pane identity.
pub fn prepare(
    shell: Shell,
    exe: &Path,
    home: &Path,
    state: &Path,
    worktree: &str,
    zdot: Option<&Path>,
) -> io::Result<Command> {
    if !state.is_absolute() || !home.is_absolute() || !exe.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    private(state)?;
    let key = format!("{:x}", Sha256::digest(worktree));
    let root = state.join(&key[..16]);
    private(&root)?;
    let scripts = [("bashrc", BASH), (".zshenv", ZENV), (".zshrc", ZRC)];
    let mut hash = Sha256::new();
    for (name, body) in scripts {
        hash.update(name);
        hash.update(body)
    }
    let digest = format!("{:x}", hash.finalize());
    let shim = root.join(&digest[..16]);
    private(&shim)?;
    for (name, body) in scripts {
        publish(&shim, name, body.as_bytes())?;
    }
    let mut cmd = Command::new(exe);
    cmd.env_clear()
        .env("HOME", home)
        .env("TERM", "xterm-256color")
        .env("COLORTERM", "truecolor")
        .env("TERM_PROGRAM", "vibe")
        .env("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION"))
        .env("FORCE_HYPERLINK", "1")
        .env("LANG", "en_US.UTF-8");
    for name in [
        "PATH",
        "USER",
        "SystemRoot",
        "USERPROFILE",
        "TEMP",
        "TMP",
        "LOCALAPPDATA",
        "APPDATA",
        "COMSPEC",
    ] {
        if let Some(value) = std::env::var_os(name) {
            cmd.env(name, value);
        }
    }
    let history = root.join(match shell {
        Shell::Bash => "bash_history",
        Shell::Zsh => "zsh_history",
        Shell::Fish => "fish_history",
        Shell::Pwsh => "pwsh_history",
        Shell::Cmd => "cmd_history",
    });
    cmd.env("VIBE_HISTORY", &history);
    match shell {
        Shell::Bash => {
            cmd.arg("--rcfile").arg(shim.join("bashrc")).arg("-i");
        }
        Shell::Zsh => {
            if let Some(dir) = zdot {
                if !dir.is_absolute() || dir.starts_with(state) {
                    return Err(io::ErrorKind::InvalidInput.into());
                }
                cmd.env("VIBE_ORIGINAL_ZDOTDIR", dir);
            }
            cmd.env("ZDOTDIR", &shim).env("VIBE_SHIM", &shim).arg("-i");
        }
        Shell::Fish => {
            cmd.env("fish_history", format!("vibe_{}", &key[..16]))
                .arg("-i");
        }
        Shell::Pwsh => {
            cmd.args(["-NoExit","-Command","[Console]::InputEncoding = [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false); Set-PSReadLineOption -HistorySavePath $env:VIBE_HISTORY"]);
        }
        Shell::Cmd => {
            cmd.args(["/K", "doskey /reinstall"]);
        }
    }
    Ok(cmd)
}
/// Relative search entries must not select a command from a project checkout.
pub fn resolve(
    name: &str,
    paths: &[PathBuf],
    cancel: &std::sync::atomic::AtomicBool,
) -> Option<PathBuf> {
    if name.is_empty() || name.contains(['/', '\\', ':', '\0']) {
        return None;
    }
    for dir in paths.iter().filter(|d| d.is_absolute()) {
        for suffix in if cfg!(windows) {
            &[".exe", ".cmd", ".bat", ""][..]
        } else {
            &[""][..]
        } {
            if cancel.load(std::sync::atomic::Ordering::Acquire) {
                return None;
            }
            let path = dir.join(format!("{name}{suffix}"));
            if let Ok(m) = path.metadata()
                && m.is_file()
            {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    if m.permissions().mode() & 0o111 == 0 {
                        continue;
                    }
                }
                return Some(path);
            }
        }
    }
    None
}
#[cfg(unix)]
#[test]
fn rc_preserved() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let state = home.join("state");
    for (shell, bin, rc) in [
        (Shell::Bash, "/bin/bash", ".bashrc"),
        (Shell::Zsh, "/bin/zsh", ".zshrc"),
    ] {
        let p = home.join(rc);
        let body = b"export CHAINED=yes\n";
        std::fs::write(&p, body).unwrap();
        let exe = Path::new(bin);
        let mut cmd = prepare(shell, exe, home, &state, "tree", None).unwrap();
        if exe.exists() {
            cmd.current_dir(home).args([
                "-c",
                r#"test "$CHAINED" = yes && test "$HISTFILE" = "$VIBE_HISTORY""#,
            ]);
            let mut pty = super::unix::Pty::spawn(cmd, 80, 24, 200).unwrap();
            let status = pty.wait().unwrap();
            assert!(status.success(), "{status:?}")
        }
        assert_eq!(std::fs::read(p).unwrap(), body)
    }
}

#[test]
fn fish_scope() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let cmd = prepare(
        Shell::Fish,
        &home.join("fish"),
        home,
        &home.join("state"),
        "tree",
        None,
    )
    .unwrap();
    assert!(!cmd.get_envs().any(|(k, _)| k == "XDG_DATA_HOME"));
    assert!(
        cmd.get_envs()
            .any(|(k, v)| k == "fish_history" && v.unwrap().to_string_lossy().starts_with("vibe_"))
    );
}
