//! Execute actions only after the TUI has surrendered the terminal.
use super::actions::{ActionKind, ActionValues, PendingAction};
use anyhow::{Context, Result, bail, ensure};
use std::path::Path;
use std::process::Command;

fn value<'a>(v: &'a ActionValues, key: &str) -> Option<&'a str> {
    v.values
        .get(key)
        .map(String::as_str)
        .filter(|s| !s.is_empty())
}
fn required<'a>(v: &'a ActionValues, key: &str) -> Result<&'a str> {
    value(v, key).with_context(|| format!("missing {key}"))
}
fn flag(v: &ActionValues, key: &str) -> Result<bool> {
    match value(v, key) {
        None | Some("false") => Ok(false),
        Some("true") => Ok(true),
        _ => bail!("invalid {key} toggle"),
    }
}
fn option(args: &mut Vec<String>, v: &ActionValues, key: &str, name: &str) {
    if let Some(s) = value(v, key) {
        args.push(name.into());
        args.push(s.into());
    }
}
fn toggle(args: &mut Vec<String>, v: &ActionValues, key: &str, name: &str) -> Result<()> {
    if flag(v, key)? {
        args.push(name.into());
    }
    Ok(())
}
fn spot_scope(v: &ActionValues) -> Result<()> {
    ensure!(
        v.target.is_spot && matches!(v.target.scope.as_str(), "global" | "user"),
        "Spot CLI only targets user-scoped repositories"
    );
    Ok(())
}
fn build(action: &PendingAction) -> Result<Vec<Vec<String>>> {
    let (kind, v) = action.parts();
    let t = &v.target;
    ensure!(
        kind.available(t),
        "action is not available for this selection"
    );
    // Never let an editable positional value be reinterpreted as a CLI option.
    ensure!(
        !t.repo.starts_with('-')
            && !t.coordinate.as_deref().is_some_and(|c| c.starts_with('-'))
            && v.values.values().all(|s| !s.starts_with('-')),
        "option-like values are not accepted; prefix relative paths with ./"
    );
    if matches!(
        kind,
        ActionKind::Forget
            | ActionKind::DeleteRemote
            | ActionKind::RemoveVersion
            | ActionKind::DeleteMessages
            | ActionKind::Gc
    ) {
        ensure!(flag(v, "confirm")?, "confirmation required");
    }
    let mut a: Vec<String> = vec!["registry".into(), "spot".into()];
    let repo = || -> Result<String> {
        ensure!(!t.repo.is_empty(), "missing repository");
        Ok(t.repo.clone())
    };
    let coordinate = || -> Result<String> {
        t.coordinate
            .clone()
            .filter(|s| !s.is_empty())
            .context("missing package coordinate")
    };
    match kind {
        ActionKind::CreateSpot => {
            a.extend([
                "create".into(),
                required(v, "alias")?.into(),
                "--title".into(),
                required(v, "title")?.into(),
            ]);
            match required(v, "mode")? {
                "raw" => a.push("--raw".into()),
                "plain" => a.push("--plain".into()),
                "encrypted" => {}
                _ => bail!("invalid mode"),
            }
            let k = required(v, "kind")?;
            ensure!(
                matches!(k, "private-channel" | "public-channel" | "supergroup"),
                "invalid chat kind"
            );
            a.extend(["--kind".into(), k.into()]);
            ensure!(
                value(v, "export_access").is_none() || value(v, "mode") == Some("encrypted"),
                "access export requires encryption"
            );
            ensure!(
                value(v, "handle").is_none() || k == "public-channel",
                "handle requires public channel"
            );
            for (key, f) in [
                ("handle", "--handle"),
                ("about", "--about"),
                ("account", "--account"),
                ("export_access", "--export-access"),
            ] {
                option(&mut a, v, key, f);
            }
        }
        ActionKind::Add => {
            let alias = required(v, "alias")?;
            let url = required(v, "url")?;
            match required(v, "kind")? {
                "spot-raw" | "spot-plain" => {
                    a.extend(["add".into(), alias.into(), url.into()]);
                    if value(v, "kind") == Some("spot-raw") {
                        a.push("--raw".into());
                    }
                    option(&mut a, v, "account", "--account");
                }
                "git" | "local" => {
                    ensure!(t.has_project, "project required");
                    a = vec![
                        "registry".into(),
                        "add".into(),
                        alias.into(),
                        url.into(),
                        "--scope".into(),
                        "project".into(),
                    ];
                    if value(v, "kind") == Some("local") {
                        a.extend(["--type".into(), "localdir".into()]);
                    }
                }
                _ => bail!("invalid repository kind"),
            }
        }
        ActionKind::Import => {
            a.extend([
                "import".into(),
                required(v, "alias")?.into(),
                required(v, "access_file")?.into(),
            ]);
            option(&mut a, v, "account", "--account");
        }
        ActionKind::Share => {
            a.extend([
                "share".into(),
                value(v, "package_dir").unwrap_or(".").into(),
                "--post".into(),
                required(v, "post")?.into(),
            ]);
            toggle(&mut a, v, "zip", "--zip")?;
            for (key, f) in [
                ("filename", "--filename"),
                ("image", "--image"),
                ("message", "--message"),
                ("account", "--account"),
            ] {
                option(&mut a, v, key, f);
            }
        }
        ActionKind::InfoAndLink => {
            spot_scope(v)?;
            let r = repo()?;
            let b = vec!["registry".into(), "spot".into(), "link".into(), r.clone()];
            a.extend(["info".into(), r]);
            return Ok(vec![a, b]);
        }
        ActionKind::EditSettings => {
            spot_scope(v)?;
            let r = repo()?;
            let mut commands = Vec::new();
            if value(v, "title").is_some() || value(v, "about").is_some() {
                let mut cmd = vec![
                    "registry".into(),
                    "spot".into(),
                    "set-meta".into(),
                    r.clone(),
                ];
                option(&mut cmd, v, "title", "--title");
                option(&mut cmd, v, "about", "--about");
                commands.push(cmd);
            }
            if let Some(depth) = value(v, "depth") {
                depth.parse::<u32>().context("invalid depth")?;
                commands.push(vec![
                    "registry".into(),
                    "spot".into(),
                    "set-depth".into(),
                    r.clone(),
                    depth.into(),
                ]);
            }
            if let Some(account) = value(v, "account") {
                commands.push(vec![
                    "registry".into(),
                    "spot".into(),
                    "set-account".into(),
                    r,
                    account.into(),
                ]);
            }
            ensure!(!commands.is_empty(), "no settings to change");
            return Ok(commands);
        }
        ActionKind::Toggle => {
            spot_scope(v)?;
            a.extend([
                if t.enabled { "local-disable" } else { "enable" }.into(),
                repo()?,
            ]);
        }
        ActionKind::Recover | ActionKind::Gc | ActionKind::Export | ActionKind::DeleteRemote => {
            spot_scope(v)?;
            let cmd = match kind {
                ActionKind::Recover => "recover",
                ActionKind::Gc => "gc",
                ActionKind::Export => "export-access",
                _ => "delete-remote",
            };
            a.extend([cmd.into(), repo()?]);
            if kind == ActionKind::Export {
                ensure!(
                    value(v, "path").is_some() ^ value(v, "post").is_some(),
                    "choose a path or a destination"
                );
                ensure!(
                    value(v, "message").is_none() || value(v, "post").is_some(),
                    "message requires destination"
                );
                if let Some(path) = value(v, "path") {
                    a.push(path.into());
                }
                option(&mut a, v, "post", "--post");
                option(&mut a, v, "message", "--message");
                toggle(&mut a, v, "zip", "--zip")?;
            }
            if kind == ActionKind::DeleteRemote {
                let peer = t.peer_id.as_deref().context("missing selected peer id")?;
                ensure!(
                    required(v, "confirm_peer")? == peer,
                    "peer confirmation does not match"
                );
                a.extend(["--confirm-peer".into(), peer.into()]);
            }
        }
        ActionKind::Sync => {
            a = vec!["registry".into(), "sync".into()];
            match t.scope.as_str() {
                "global" | "user" => a.push("--global".into()),
                "project" | "local" => ensure!(t.has_project, "project required"),
                _ => bail!("unsupported registry scope"),
            }
        }
        ActionKind::Forget => {
            if t.is_spot {
                spot_scope(v)?;
                a.extend(["forget".into(), repo()?]);
            } else {
                let scope = match t.scope.as_str() {
                    "global" | "user" => "user",
                    "project" => "project",
                    "local" => "local",
                    _ => bail!("unsupported registry scope"),
                };
                a = vec![
                    "registry".into(),
                    "remove".into(),
                    "registry".into(),
                    repo()?,
                    "--scope".into(),
                    scope.into(),
                ];
            }
        }
        ActionKind::Install => {
            let coord = coordinate()?;
            let (name, version) = coord
                .rsplit_once('@')
                .context("installation requires an exact version")?;
            ensure!(
                !name.is_empty() && !version.is_empty(),
                "installation requires an exact version"
            );
            a = vec![
                "install".into(),
                format!("{name}@={}", version.trim_start_matches('=')),
            ];
            match required(v, "target")? {
                "global" => a.push("--global".into()),
                "project" => ensure!(t.has_project, "project required"),
                _ => bail!("invalid installation target"),
            }
            toggle(&mut a, v, "refresh", "--refresh")?;
        }
        ActionKind::Publish
        | ActionKind::EditCaption
        | ActionKind::UpdateMeta
        | ActionKind::RemoveVersion
        | ActionKind::DeleteMessages => {
            spot_scope(v)?;
            let cmd = match kind {
                ActionKind::Publish => "publish",
                ActionKind::EditCaption => "edit-message",
                ActionKind::UpdateMeta => "update-meta",
                ActionKind::RemoveVersion => "remove",
                _ => "delete-messages",
            };
            a.extend(["pkg".into(), cmd.into(), repo()?]);
            if kind == ActionKind::Publish {
                a.push(value(v, "package_dir").unwrap_or(".").into());
            } else {
                a.push(coordinate()?);
            }
            ensure!(
                value(v, "message").is_none() || value(v, "message_file").is_none(),
                "message and message file conflict"
            );
            if kind == ActionKind::EditCaption {
                ensure!(
                    value(v, "message").is_some() || value(v, "message_file").is_some(),
                    "message required"
                );
            }
            if kind == ActionKind::Publish {
                ensure!(
                    !flag(v, "delete_old")? || flag(v, "replace")?,
                    "delete-old requires replace"
                );
            }
            for (key, f) in [
                ("replace", "--replace"),
                ("delete_old", "--delete-old"),
                ("new_meta", "--new-meta"),
                ("zip", "--zip"),
            ] {
                let allowed = match key {
                    "replace" | "delete_old" | "zip" => kind == ActionKind::Publish,
                    _ => matches!(
                        kind,
                        ActionKind::Publish | ActionKind::UpdateMeta | ActionKind::RemoveVersion
                    ),
                };
                if allowed {
                    toggle(&mut a, v, key, f)?;
                }
            }
            for (key, f) in [
                ("filename", "--filename"),
                ("image", "--image"),
                ("message", "--message"),
                ("message_file", "--message-file"),
                ("description", "--description"),
            ] {
                let allowed = match key {
                    "filename" => kind == ActionKind::Publish,
                    "image" | "description" => {
                        matches!(kind, ActionKind::Publish | ActionKind::UpdateMeta)
                    }
                    _ => matches!(kind, ActionKind::Publish | ActionKind::EditCaption),
                };
                if allowed {
                    option(&mut a, v, key, f);
                }
            }
            ensure!(
                kind != ActionKind::Publish
                    || value(v, "description").is_none()
                    || (value(v, "message").is_none() && value(v, "message_file").is_none()),
                "description conflicts with message"
            );
        }
    }
    Ok(vec![a])
}
pub fn execute(action: &PendingAction, root: &Path, offline: bool) -> Result<()> {
    for mut args in build(action)? {
        let kind = action.parts().0;
        if matches!(
            kind,
            ActionKind::CreateSpot
                | ActionKind::Add
                | ActionKind::Import
                | ActionKind::Share
                | ActionKind::Export
                | ActionKind::EditSettings
                | ActionKind::EditCaption
                | ActionKind::UpdateMeta
                | ActionKind::Publish
                | ActionKind::DeleteRemote
        ) {
            use clap::Parser;
            if kind == ActionKind::Add && args.get(1).is_some_and(|s| s == "add") {
                args.push("--path".into());
                args.push(root.to_string_lossy().into_owned());
            }
            let mut cli =
                crate::cli::Cli::try_parse_from(std::iter::once("vibe".to_owned()).chain(args))
                    .map_err(|_| anyhow::anyhow!("invalid action parameters"))?;
            let ctx = crate::output::Context::from_flags(
                false,
                false,
                None,
                false,
                crate::cli::AgentModeArg::Auto,
            );
            let ctx = ctx.with_progress(false, crate::output::ProgressMode::Interactive);
            let progress = crate::commands::tg_progress::install(&ctx);
            let _attendance = crate::commands::tg_auth::scope(&ctx, offline);
            bind_paths(&mut cli.command, root);
            if let crate::cli::Command::Registry(registry) = cli.command {
                let result = crate::commands::registry::run(&ctx, registry, offline);
                progress.complete(result.is_ok());
                result.map_err(|_| {
                    anyhow::anyhow!(
                        "{}",
                        crate::commands::tg_i18n::tr(
                            "The operation failed. Check the fields, account and permissions.",
                            "Операция не выполнена. Проверьте поля, учётную запись и права доступа."
                        )
                    )
                })?;
            } else {
                bail!("invalid action command");
            }
            continue;
        }
        let mut command = Command::new(std::env::current_exe()?);
        command.current_dir(root);
        if offline {
            command.arg("--offline");
        }
        let status = command
            .args(args)
            .status()
            .context("failed to launch command")?;
        ensure!(status.success(), "command failed ({status})");
    }
    Ok(())
}

/// Direct dispatch does not change process-wide cwd (catalog loaders can still be active).
fn bind_paths(command: &mut crate::cli::Command, root: &Path) {
    use crate::cli::{
        Command, RegistrySubcommand as R, TgSpotPkgSubcommand as P, TgSpotSubcommand as S,
    };
    let Command::Registry(a) = command else {
        return;
    };
    let Some(R::Spot { spot, .. }) = &mut a.command else {
        return;
    };
    let bind = |p: &mut std::path::PathBuf| {
        *p = root.join(&*p);
    };
    let opt = |p: &mut Option<std::path::PathBuf>| {
        if let Some(p) = p {
            bind(p);
        }
    };
    match &mut spot.command {
        S::Create { export_access, .. } => opt(export_access),
        S::Share {
            package_dir,
            image,
            message_file,
            ..
        } => {
            bind(package_dir);
            opt(image);
            opt(message_file);
        }
        S::ExportAccess {
            path, message_file, ..
        } => {
            opt(path);
            opt(message_file);
        }
        S::Import { access_file, .. }
            if vibe_registry::spot::share_link::parse_telegram_message_link(access_file)
                .is_none() =>
        {
            *access_file = root.join(&*access_file).to_string_lossy().into_owned();
        }
        S::Pkg(a) => match &mut a.command {
            P::Publish {
                package_dir,
                cover,
                message_file,
                ..
            } => {
                bind(package_dir);
                opt(cover);
                opt(message_file);
            }
            P::EditMessage { message_file, .. } => opt(message_file),
            P::UpdateMeta { cover, .. } => opt(cover),
            _ => {}
        },
        _ => {}
    }
}
#[cfg(test)]
mod tests {
    use super::super::actions::ActionTarget;
    use super::*;
    #[test]
    fn publish_and_destructive_actions_use_the_expected_cli_grammar() {
        use ActionKind::*;
        use clap::Parser;
        let t = ActionTarget {
            repo: "demo".into(),
            coordinate: Some("org.demo/pkg@1.2.3".into()),
            peer_id: Some("peer_42".into()),
            is_spot: true,
            enabled: true,
            scope: "global".into(),
            ..Default::default()
        };
        for (kind, inputs) in [
            (
                Publish,
                vec![
                    ("package_dir", "."),
                    ("replace", "true"),
                    ("delete_old", "true"),
                ],
            ),
            (
                DeleteRemote,
                vec![("confirm", "true"), ("confirm_peer", "peer_42")],
            ),
            (RemoveVersion, vec![("confirm", "true")]),
            (Install, vec![("target", "global"), ("refresh", "true")]),
        ] {
            let a = kind.pending(
                t.clone(),
                inputs
                    .into_iter()
                    .map(|(k, v)| (k.into(), v.into()))
                    .collect(),
            );
            let calls = build(&a).unwrap();
            assert_eq!(calls.len(), 1);
            let args = &calls[0];
            assert!(
                crate::cli::Cli::try_parse_from(
                    std::iter::once("vibe").chain(args.iter().map(String::as_str))
                )
                .is_ok()
            );
            if kind == Publish {
                assert_eq!(
                    args,
                    &[
                        "registry",
                        "spot",
                        "pkg",
                        "publish",
                        "demo",
                        ".",
                        "--replace",
                        "--delete-old"
                    ]
                );
            }
        }
        assert!(build(&DeleteRemote.pending(t, Default::default())).is_err());
    }
}
