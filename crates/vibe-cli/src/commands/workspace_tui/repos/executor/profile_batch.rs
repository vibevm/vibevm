//! Ordered, fail-closed profile writes. A batch is not a transaction and is never retried.
use super::{ActionKind, PendingAction, build, dispatch, flag, identity, value};
use anyhow::{Context, Result, ensure};
use clap::Parser;
use std::path::Path;

fn coordinate(action: &PendingAction) -> Result<&str> {
    let target = &action.parts().1.target;
    let coordinate = target
        .coordinate
        .as_deref()
        .context("missing selected package coordinate")?;
    let (package, version) = coordinate
        .rsplit_once('@')
        .context("an exact package version is required")?;
    let (group, name) = package
        .split_once('/')
        .context("invalid package coordinate")?;
    vibe_core::Group::parse(group)?;
    vibe_core::PackageName::parse(name)?;
    semver::Version::parse(version).context("an exact package version is required")?;
    ensure!(
        coordinate.trim() == coordinate && group.trim() == group,
        "invalid package coordinate"
    );
    Ok(coordinate)
}

fn replacement(action: &PendingAction, root: &Path) -> Result<()> {
    if action.parts().0 != ActionKind::Publish {
        return Ok(());
    }
    let values = action.parts().1;
    ensure!(
        flag(values, "replace")?,
        "profile archive replacement requires --replace"
    );
    let path = root.join(value(values, "package_dir").unwrap_or("."));
    let manifest = vibe_core::manifest::Manifest::read(path.join("vibe.toml"))
        .map_err(|_| anyhow::anyhow!("cannot verify replacement package manifest"))?;
    let package = manifest
        .require_package()
        .map_err(|_| anyhow::anyhow!("replacement manifest has no package"))?;
    ensure!(
        format!("{}/{}@{}", package.group, package.name, package.version) == coordinate(action)?,
        "replacement package does not match the selected exact coordinate"
    );
    Ok(())
}

fn prepare(actions: &[PendingAction], root: &Path) -> Result<Vec<Vec<String>>> {
    use ActionKind::{EditCaption, Publish, UpdateMeta};
    let first = actions.first().context("profile batch is empty")?;
    let selected = &first.parts().1.target;
    let selected_coordinate = coordinate(first)?;
    ensure!(
        !selected.repo.is_empty()
            && selected
                .registry_identity
                .as_ref()
                .is_some_and(|s| !s.is_empty()),
        "missing selected repository identity"
    );
    let kinds: Vec<_> = actions.iter().map(|action| action.parts().0).collect();
    ensure!(
        matches!(
            kinds.as_slice(),
            [EditCaption]
                | [UpdateMeta]
                | [EditCaption, UpdateMeta]
                | [Publish]
                | [Publish, UpdateMeta]
        ),
        "unsupported or redundant profile batch"
    );
    let mut commands = Vec::new();
    for action in actions {
        let (kind, values) = action.parts();
        let target = &values.target;
        ensure!(
            target.repo == selected.repo
                && target.scope == selected.scope
                && target.registry_identity == selected.registry_identity
                && target.peer_id == selected.peer_id
                && target.channel == selected.channel
                && target.is_spot
                && target.enabled
                && coordinate(action)? == selected_coordinate,
            "profile batch destination changed"
        );
        let allowed: &[&str] = match kind {
            Publish => &[
                "package_dir",
                "replace",
                "delete_old",
                "zip",
                "image",
                "message",
                "message_file",
                "description",
                "filename",
                "new_meta",
            ],
            EditCaption => &["message", "message_file"],
            UpdateMeta => &["description", "image", "new_meta"],
            _ => &[],
        };
        ensure!(
            values
                .values
                .keys()
                .all(|key| allowed.contains(&key.as_str())),
            "unsupported profile field"
        );
        if kind == UpdateMeta {
            ensure!(
                values.values.contains_key("description")
                    || value(values, "image").is_some()
                    || flag(values, "new_meta")?,
                "no META changes to apply"
            );
            ensure!(
                !values.values.get("image").is_some_and(String::is_empty),
                "removing the cover is not supported"
            );
        }
        replacement(action, root)?;
        let mut built = build(action)?;
        ensure!(
            built.len() == 1,
            "profile step must contain exactly one command"
        );
        let command = built.remove(0);
        crate::cli::Cli::try_parse_from(
            std::iter::once("vibe").chain(command.iter().map(String::as_str)),
        )
        .map_err(|_| anyhow::anyhow!("invalid profile action parameters"))?;
        commands.push(command);
    }
    Ok(commands)
}

pub(in crate::commands::workspace_tui) fn run_profile_batch(
    actions: Vec<PendingAction>,
    root: &Path,
    offline: bool,
    mut context: impl FnMut() -> crate::output::Context,
) -> Result<()> {
    if actions
        .first()
        .is_some_and(|a| matches!(a.parts().0, ActionKind::EditSettings | ActionKind::Toggle))
    {
        return super::repo_batch::run(&actions, root, offline, context);
    }
    execute(
        &actions,
        root,
        |action| identity::validate_profile_target(&action.parts().1.target),
        |args| dispatch::run(args, root, offline, &context()),
    )
}

fn execute(
    actions: &[PendingAction],
    root: &Path,
    mut validate: impl FnMut(&PendingAction) -> Result<()>,
    mut dispatch: impl FnMut(Vec<String>) -> Result<()>,
) -> Result<()> {
    let commands = prepare(actions, root)?;
    // Validate every declaration before the first write, then again before each step.
    for action in actions {
        validate(action)?;
    }
    for (action, command) in actions.iter().zip(commands) {
        validate(action)?;
        replacement(action, root)?;
        dispatch(command)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
