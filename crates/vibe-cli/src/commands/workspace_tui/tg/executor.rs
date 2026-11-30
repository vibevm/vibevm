//! Execute only after the TUI has yielded the terminal.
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
pub fn execute(action: &PendingAction, root: &Path, offline: bool) -> Result<()> {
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
