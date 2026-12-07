//! Environment/PATH/cwd/argument assembly and native process execution.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::process::Command;

use crate::config::ResolvedConfig;

fn is_path_key(key: &str) -> bool {
    #[cfg(windows)]
    {
        key.eq_ignore_ascii_case("PATH")
    }
    #[cfg(not(windows))]
    {
        key == "PATH"
    }
}

/// Build the configured `Command` from a resolved launcher config, pass-through
/// CLI arguments, and the ambient `PATH` value.
pub(crate) fn build_command(
    config: &ResolvedConfig,
    passthrough_args: &[OsString],
    ambient_path: Option<&OsStr>,
) -> Result<Command, String> {
    let mut cmd = Command::new(&config.target);

    if let Some(cwd) = &config.working_directory {
        cmd.current_dir(cwd);
    }

    // Track effective base PATH across env_unset -> env_set -> path_prepend.
    let mut effective_path: Option<OsString> = ambient_path.map(OsStr::to_os_string);

    for key in &config.env_unset {
        cmd.env_remove(key);
        if is_path_key(key) {
            effective_path = None;
        }
    }

    for (key, val) in &config.env_set {
        cmd.env(key, val);
        if is_path_key(key) {
            effective_path = Some(OsString::from(val));
        }
    }

    if !config.path_prepend.is_empty() {
        let mut entries: Vec<PathBuf> = config.path_prepend.clone();
        if let Some(base) = effective_path.as_deref()
            && !base.is_empty()
        {
            entries.extend(std::env::split_paths(base));
        }
        let joined = std::env::join_paths(entries)
            .map_err(|err| format!("failed to join PATH entries: {err}"))?;
        cmd.env("PATH", joined);
    }

    cmd.args(&config.args);
    cmd.args(passthrough_args);

    Ok(cmd)
}

/// Execute the configured target binary.
///
/// On Unix, replaces the current process directly via `CommandExt::exec` (`execve`).
/// On Windows, spawns the target directly via `CreateProcessW` (never `cmd.exe`),
/// inherits stdio, waits for exit, and forwards the child's exit code.
#[cfg(unix)]
pub(crate) fn execute(config: &ResolvedConfig, passthrough_args: &[OsString]) -> ! {
    use std::os::unix::process::CommandExt;

    let mut cmd = match build_command(
        config,
        passthrough_args,
        std::env::var_os("PATH").as_deref(),
    ) {
        Ok(cmd) => cmd,
        Err(err) => {
            eprintln!("vibe-exe-runner: {err}");
            std::process::exit(126);
        }
    };

    let err = cmd.exec();
    let code = match err.kind() {
        std::io::ErrorKind::NotFound => 127,
        _ => 126,
    };
    eprintln!(
        "vibe-exe-runner: failed to exec '{}': {err}",
        config.target.display()
    );
    std::process::exit(code);
}

#[cfg(windows)]
pub(crate) fn execute(config: &ResolvedConfig, passthrough_args: &[OsString]) -> ! {
    let mut cmd = match build_command(
        config,
        passthrough_args,
        std::env::var_os("PATH").as_deref(),
    ) {
        Ok(cmd) => cmd,
        Err(err) => {
            eprintln!("vibe-exe-runner: {err}");
            std::process::exit(126);
        }
    };

    cmd.stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit());

    match cmd.status() {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(err) => {
            let code = match err.kind() {
                std::io::ErrorKind::NotFound => 127,
                _ => 126,
            };
            eprintln!(
                "vibe-exe-runner: failed to spawn '{}': {err}",
                config.target.display()
            );
            std::process::exit(code);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_applies_env_path_prepend_and_arg_order() {
        let cfg = ResolvedConfig {
            target: PathBuf::from("/usr/bin/env"),
            args: vec!["--fixed".to_owned(), "one".to_owned()],
            env_set: vec![("FOO".to_owned(), "bar".to_owned())],
            env_unset: vec!["REMOVE_ME".to_owned()],
            path_prepend: vec![PathBuf::from("/first/bin"), PathBuf::from("/second/bin")],
            working_directory: Some(PathBuf::from("/tmp")),
        };
        let passthrough = vec![OsString::from("--user"), OsString::from("two")];
        let base_path =
            std::env::join_paths([PathBuf::from("/usr/bin"), PathBuf::from("/bin")]).unwrap();

        let cmd = build_command(&cfg, &passthrough, Some(base_path.as_os_str()))
            .expect("build_command must succeed");

        assert_eq!(cmd.get_program(), OsStr::new("/usr/bin/env"));
        assert_eq!(cmd.get_current_dir(), Some(PathBuf::from("/tmp").as_path()));

        let args: Vec<&OsStr> = cmd.get_args().collect();
        assert_eq!(
            args,
            vec![
                OsStr::new("--fixed"),
                OsStr::new("one"),
                OsStr::new("--user"),
                OsStr::new("two"),
            ]
        );

        let envs: Vec<(&OsStr, Option<&OsStr>)> = cmd.get_envs().collect();
        assert!(envs.contains(&(OsStr::new("REMOVE_ME"), None)));
        assert!(envs.contains(&(OsStr::new("FOO"), Some(OsStr::new("bar")))));

        let expected_path = std::env::join_paths([
            PathBuf::from("/first/bin"),
            PathBuf::from("/second/bin"),
            PathBuf::from("/usr/bin"),
            PathBuf::from("/bin"),
        ])
        .unwrap();
        assert!(envs.contains(&(OsStr::new("PATH"), Some(expected_path.as_os_str()))));
    }
}
