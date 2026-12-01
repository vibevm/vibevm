//! Execute background actions in-process; only login owns the terminal.
use super::actions::PendingAction;
use anyhow::{Context, Result, bail, ensure};
use std::{path::Path, process::Command};

fn argument(value: &str) -> Result<&str> {
    ensure!(
        !value.trim().is_empty() && !value.starts_with('-') && !value.chars().any(char::is_control),
        "invalid argument"
    );
    Ok(value)
}
fn build(action: &PendingAction) -> Result<Vec<String>> {
    use PendingAction::*;
    let mut args = vec!["tg".to_owned()];
    match action {
        Login {
            phone,
            alias,
            storage,
        } => {
            args.push("login".into());
            args.push(if *phone { "--phone" } else { "--qr" }.into());
            match storage.as_str() {
                "auto" => {}
                "keyring" => args.push("--keyring".into()),
                "file" => args.push("--no-keyring".into()),
                _ => bail!("invalid storage"),
            }
            if !alias.is_empty() {
                args.extend(["--name".into(), argument(alias)?.into()]);
            }
        }
        Default { account } => args.extend(["default".into(), argument(account)?.into()]),
        Status { account } => args.extend([
            "status".into(),
            "--account".into(),
            argument(account)?.into(),
            "--check".into(),
        ]),
        Rename { account, new } => args.extend([
            "rename".into(),
            argument(account)?.into(),
            argument(new)?.into(),
        ]),
        Rebind { repo, account } => {
            args = vec![
                "registry".into(),
                "spot".into(),
                "set-account".into(),
                argument(repo)?.into(),
                argument(account)?.into(),
            ];
        }
        Start { mode } => {
            ensure!(
                matches!(mode.as_str(), "auto" | "tty" | "gui" | "deny-all"),
                "invalid confirm mode"
            );
            args.extend([
                "daemon".into(),
                "start".into(),
                "--confirm-mode".into(),
                mode.clone(),
            ]);
        }
        Stop => args.extend(["daemon".into(), "stop".into()]),
        Remove {
            account,
            replacement,
            confirmed,
        }
        | Revoke {
            account,
            replacement,
            confirmed,
        } => {
            ensure!(*confirmed, "confirmation required");
            args.extend([
                if matches!(action, Remove { .. }) {
                    "remove"
                } else {
                    "logout"
                }
                .into(),
                argument(account)?.into(),
                "--yes".into(),
            ]);
            if !replacement.is_empty() {
                args.extend(["--new-default".into(), argument(replacement)?.into()]);
            }
        }
        Clear { confirmed } => {
            ensure!(*confirmed, "confirmation required");
            args.extend(["cache".into(), "clear".into()]);
        }
        StopAll { confirmed } => {
            ensure!(*confirmed, "confirmation required");
            args.extend(["daemon".into(), "stop-all".into(), "--force".into()]);
        }
    }
    Ok(args)
}
pub(in crate::commands::workspace_tui) fn run_task(
    action: PendingAction,
    root: &Path,
    offline: bool,
    mut context: impl FnMut() -> crate::output::Context,
) -> Result<()> {
    ensure!(
        !matches!(action, PendingAction::Login { .. }),
        "login requires the interactive terminal"
    );
    let args = build(&action)?;
    let mut run =
        |args| super::super::repos::executor::dispatch::run(args, root, offline, &context());
    run(args)?;
    if matches!(action, PendingAction::Status { .. }) {
        run(vec!["tg".into(), "list".into()])?;
        run(vec!["tg".into(), "daemon".into(), "status".into()])?;
    }
    Ok(())
}

/// The sole suspend-and-run exception: QR / phone / two-factor login.
pub fn execute(action: &PendingAction, root: &Path, offline: bool) -> Result<()> {
    ensure!(
        matches!(action, PendingAction::Login { .. }),
        "only login may suspend the terminal"
    );
    let args = build(action)?;
    let mut command = Command::new(std::env::current_exe().context("locating vibe executable")?);
    command.current_dir(root);
    if offline {
        command.arg("--offline");
    }
    let status = command.args(args).status().context("starting vibe")?;
    ensure!(status.success(), "vibe command failed: {status}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_login_can_use_the_suspended_terminal() {
        let root = Path::new(".");
        assert!(execute(&PendingAction::Stop, root, true).is_err());
        let mut contexts = 0;
        let result = run_task(
            PendingAction::Login {
                phone: false,
                alias: String::new(),
                storage: "auto".into(),
            },
            root,
            true,
            || {
                contexts += 1;
                crate::output::Context::from_flags(
                    false,
                    true,
                    None,
                    false,
                    crate::cli::AgentModeArg::Auto,
                )
            },
        );
        assert!(result.is_err());
        assert_eq!(contexts, 0);
    }
    #[test]
    fn destructive_actions_require_confirmation_and_use_real_grammar() {
        let remove = PendingAction::Remove {
            account: "work".into(),
            replacement: "other".into(),
            confirmed: false,
        };
        assert!(build(&remove).is_err());
        let revoke = PendingAction::Revoke {
            account: "work".into(),
            replacement: "other".into(),
            confirmed: true,
        };
        assert_eq!(
            build(&revoke).ok(),
            Some(
                vec!["tg", "logout", "work", "--yes", "--new-default", "other"]
                    .into_iter()
                    .map(String::from)
                    .collect()
            )
        );
    }
}
