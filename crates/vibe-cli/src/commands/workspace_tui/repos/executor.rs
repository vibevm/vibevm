//! Build and dispatch structured repository tasks without yielding the terminal.
use super::actions::{ActionKind, ActionValues, PendingAction};
use anyhow::{Context, Result, bail, ensure};
use std::path::Path;
pub(in crate::commands::workspace_tui) mod dispatch;
mod identity;
mod profile_batch;
mod repo_batch;
pub(in crate::commands::workspace_tui) use identity::prepare_delete_target;
pub(in crate::commands::workspace_tui) use profile_batch::run_profile_batch;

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
// Empty text is meaningful: an explicit clear must not disappear as an absent option.
fn text_option(args: &mut Vec<String>, v: &ActionValues, key: &str, name: &str) {
    if let Some(s) = v.values.get(key) {
        args.extend([name.into(), s.clone()]);
    }
}
fn message(v: &ActionValues) -> Result<()> {
    ensure!(
        !v.values.contains_key("message") || value(v, "message_file").is_none(),
        "message and message file conflict"
    );
    Ok(())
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
            match value(v, "data_transport") {
                None | Some("telegram") => {
                    ensure!(value(v, "tracker").is_none(), "tracker requires torrent")
                }
                Some("torrent") => {
                    a.push("--torrent".into());
                    if let Some(tracker) = value(v, "tracker") {
                        ensure!(
                            super::transport::valid_tracker(tracker),
                            "invalid tracker URL"
                        );
                        option(&mut a, v, "tracker", "--tracker");
                    }
                }
                _ => bail!("invalid data transport"),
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
            message(v)?;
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
                ("message_file", "--message-file"),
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
            if v.values.contains_key("title") || v.values.contains_key("about") {
                ensure!(
                    !v.values.get("title").is_some_and(|s| s.trim().is_empty()),
                    "channel title cannot be empty"
                );
                let mut cmd = vec![
                    "registry".into(),
                    "spot".into(),
                    "set-meta".into(),
                    r.clone(),
                ];
                text_option(&mut cmd, v, "title", "--title");
                text_option(&mut cmd, v, "about", "--about");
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
                message(v)?;
                ensure!(
                    value(v, "path").is_some() ^ value(v, "post").is_some(),
                    "choose a path or a destination"
                );
                ensure!(
                    (!v.values.contains_key("message") && value(v, "message_file").is_none())
                        || value(v, "post").is_some(),
                    "message requires destination"
                );
                if let Some(path) = value(v, "path") {
                    a.push(path.into());
                }
                option(&mut a, v, "post", "--post");
                option(&mut a, v, "message", "--message");
                option(&mut a, v, "message_file", "--message-file");
                toggle(&mut a, v, "zip", "--zip")?;
            }
            if kind == ActionKind::Gc {
                if flag(v, "prune")? {
                    ensure!(flag(v, "confirm")?, "confirmation required");
                    let plan = required(v, "expected_plan")?;
                    ensure!(
                        plan.len() == 64 && plan.bytes().all(|b| b.is_ascii_hexdigit()),
                        "missing verified GC plan"
                    );
                    a.extend(["--yes".into(), "--expected-plan".into(), plan.into()]);
                } else {
                    a.push("--dry-run".into());
                }
            }
            if kind == ActionKind::DeleteRemote {
                let peer = t.peer_id.as_deref().context("missing selected peer id")?;
                ensure!(
                    !peer.is_empty() && !peer.chars().any(char::is_control),
                    "invalid selected peer identity"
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
            message(v)?;
            if kind == ActionKind::EditCaption {
                ensure!(
                    v.values.contains_key("message") || value(v, "message_file").is_some(),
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
                    if matches!(key, "message" | "description") {
                        text_option(&mut a, v, key, f);
                    } else {
                        option(&mut a, v, key, f);
                    }
                }
            }
            ensure!(
                kind != ActionKind::Publish
                    || !v.values.contains_key("description")
                    || (!v.values.contains_key("message") && value(v, "message_file").is_none()),
                "description conflicts with message"
            );
        }
    }
    Ok(vec![a])
}

fn noninteractive(args: &mut Vec<String>) {
    let cmd = args.get(2).map(String::as_str);
    if args.first().is_some_and(|s| s == "install") {
        args.push("--assume-yes".into());
    } else if args.get(1).is_some_and(|s| s == "spot")
        && (matches!(cmd, Some("add" | "import" | "share" | "export-access"))
            || (cmd == Some("pkg") && args.get(3).is_some_and(|s| s == "delete-messages")))
    {
        args.push("--yes".into());
    }
}
pub(in crate::commands::workspace_tui) fn run_task(
    action: PendingAction,
    root: &Path,
    offline: bool,
    mut context: impl FnMut() -> crate::output::Context,
) -> Result<()> {
    let commands = build(&action)?;
    if action.parts().0 == ActionKind::DeleteRemote {
        identity::validate_delete_target(&action.parts().1.target)?;
    }
    for mut args in commands {
        noninteractive(&mut args);
        dispatch::run(args, root, offline, &context())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
