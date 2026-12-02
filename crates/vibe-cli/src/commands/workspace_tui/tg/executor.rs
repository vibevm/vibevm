//! Execute background actions in-process; only login owns the terminal.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#root");
use super::actions::PendingAction;
use anyhow::{Context, Result, bail, ensure};
use std::{path::Path, process::Command};

mod batch;
mod pin;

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
        Torrent(_) => bail!("torrent action requires local executor"),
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
        CheckAll { .. } | RebindAll { .. } | SetPin { .. } | ClearPin { .. } => {
            bail!("action requires the dedicated in-process executor")
        }
        CreateSpot { .. } | Share { .. } | Info { .. } | Toggle { .. } => {
            bail!("repository action requires workspace routing")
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
    match &action {
        PendingAction::Torrent(mutation) => {
            return super::torrent_actions::execute(mutation, &context());
        }
        PendingAction::CheckAll { accounts } => {
            return batch::check_all(accounts, root, offline, &mut context);
        }
        PendingAction::RebindAll { repos, account } => {
            return batch::rebind_all(repos, account, root, offline, &mut context);
        }
        PendingAction::SetPin {
            account,
            current,
            pin,
        } => {
            return pin::change(account, current.expose(), Some(pin.expose()), &context());
        }
        PendingAction::ClearPin { account, current } => {
            return pin::change(account, current.expose(), None, &context());
        }
        _ => {}
    }
    let args = build(&action)?;
    let mut run =
        |args| super::super::repos::executor::dispatch::run(args, root, offline, &context());
    // CLI start is intentionally idempotent and keeps an existing daemon's mode.
    // An explicit Start action is a restart; never force-stop or stop all daemons.
    // Validate the new mode with build() before touching the current daemon.
    if matches!(action, PendingAction::Start { .. }) {
        ensure!(!offline, "daemon restart is unavailable offline");
        run(vec!["tg".into(), "daemon".into(), "stop".into()])?;
    }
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
    fn routed_and_secret_actions_cannot_bypass_dedicated_execution() {
        use super::super::actions::SecretPin;
        let actions = [
            PendingAction::CreateSpot {
                account: "work".into(),
            },
            PendingAction::Share {
                repo: "repo".into(),
            },
            PendingAction::Info {
                repo: "repo".into(),
            },
            PendingAction::Toggle {
                repo: "repo".into(),
                enabled: true,
            },
            PendingAction::CheckAll {
                accounts: vec!["work".into()],
            },
            PendingAction::RebindAll {
                repos: vec!["repo".into()],
                account: "work".into(),
            },
            PendingAction::SetPin {
                account: "id".into(),
                current: SecretPin::from("SECRET_OLD".to_owned()),
                pin: SecretPin::from("SECRET_NEW".to_owned()),
            },
            PendingAction::ClearPin {
                account: "id".into(),
                current: SecretPin::from("SECRET_OLD".to_owned()),
            },
        ];
        for action in actions {
            assert!(build(&action).is_err());
            assert!(!format!("{action:?}").contains("SECRET"));
            assert!(execute(&action, Path::new("."), true).is_err());
        }
        assert!(
            build(&PendingAction::Start {
                mode: "invalid".into()
            })
            .is_err()
        );
        for action in [
            PendingAction::Clear { confirmed: false },
            PendingAction::StopAll { confirmed: false },
        ] {
            assert!(build(&action).is_err());
        }
    }
    #[test]
    fn invalid_restart_and_routed_actions_have_no_dispatch_side_effects() {
        let mut contexts = 0;
        for action in [
            PendingAction::Start {
                mode: "--gui".into(),
            },
            PendingAction::Share {
                repo: "repo".into(),
            },
            PendingAction::Toggle {
                repo: "repo".into(),
                enabled: false,
            },
        ] {
            assert!(
                run_task(action, Path::new("."), false, || {
                    contexts += 1;
                    crate::output::Context::from_flags(
                        false,
                        true,
                        None,
                        false,
                        crate::cli::AgentModeArg::Auto,
                    )
                })
                .is_err()
            );
        }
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
