//! Minimal repository edits, checked against predicted declarations between steps.
use super::super::actions::ActionTarget;
use super::{identity, *};
use vibe_core::manifest::RegistrySection;

struct Step {
    args: Vec<String>,
    expected: RegistrySection,
    next: RegistrySection,
}
fn same_target(a: &ActionTarget, b: &ActionTarget) -> bool {
    a.repo == b.repo
        && a.scope == b.scope
        && a.registry_identity == b.registry_identity
        && a.peer_id == b.peer_id
        && a.channel == b.channel
        && a.enabled == b.enabled
        && a.is_spot == b.is_spot
        && a.coordinate.is_none()
        && b.coordinate.is_none()
}
fn prepare(actions: &[PendingAction], registry: RegistrySection) -> Result<Vec<Step>> {
    let first = actions.first().context("empty repository batch")?;
    let target = &first.parts().1.target;
    ensure!(
        target.coordinate.is_none() && target.is_spot && target.registry_identity.is_some(),
        "missing repository identity"
    );
    ensure!(
        super::super::actions::registry_identity(&registry) == target.registry_identity,
        "repository changed; reopen the card"
    );
    let kinds: Vec<_> = actions.iter().map(|a| a.parts().0).collect();
    ensure!(
        matches!(
            kinds.as_slice(),
            [ActionKind::EditSettings]
                | [ActionKind::Toggle]
                | [ActionKind::EditSettings, ActionKind::Toggle]
        ),
        "unsupported repository batch"
    );
    let mut expected = registry;
    let mut steps = Vec::new();
    for action in actions {
        let (kind, values) = action.parts();
        ensure!(
            same_target(target, &values.target),
            "repository batch destination changed"
        );
        ensure!(
            values
                .values
                .keys()
                .all(|k| kind == ActionKind::EditSettings
                    && ["title", "about", "depth", "account"].contains(&k.as_str())),
            "unsupported repository field"
        );
        let commands = build(action)?;
        for args in commands {
            let mut next = expected.clone();
            match args.get(2).map(String::as_str) {
                Some("set-depth") => {
                    next.spot
                        .as_mut()
                        .context("missing Spot declaration")?
                        .depth = Some(required(values, "depth")?.parse()?)
                }
                Some("set-account") => {
                    let account = required(values, "account")?;
                    next.spot
                        .as_mut()
                        .context("missing Spot declaration")?
                        .account = (account != "default").then(|| account.into());
                }
                Some("enable") => next.enabled = true,
                Some("local-disable") => next.enabled = false,
                Some("set-meta") => {}
                _ => bail!("unsupported repository command"),
            }
            use clap::Parser;
            crate::cli::Cli::try_parse_from(
                std::iter::once("vibe").chain(args.iter().map(String::as_str)),
            )
            .map_err(|_| anyhow::anyhow!("invalid repository profile parameters"))?;
            steps.push(Step {
                args,
                expected,
                next: next.clone(),
            });
            expected = next;
        }
    }
    Ok(steps)
}
fn execute(
    actions: &[PendingAction],
    mut load: impl FnMut(&ActionTarget) -> Result<RegistrySection>,
    mut dispatch: impl FnMut(Vec<String>) -> Result<()>,
) -> Result<()> {
    let target = &actions
        .first()
        .context("empty repository batch")?
        .parts()
        .1
        .target;
    let steps = prepare(actions, load(target)?)?;
    for step in steps {
        let actual = load(target)?;
        ensure!(
            super::super::actions::registry_identity(&actual)
                == super::super::actions::registry_identity(&step.expected),
            "repository changed; reopen and approve again"
        );
        dispatch(step.args)?;
        let actual = load(target)?;
        ensure!(
            super::super::actions::registry_identity(&actual)
                == super::super::actions::registry_identity(&step.next),
            "repository changed during batch; no further writes made"
        );
    }
    Ok(())
}
pub(super) fn run(
    actions: &[PendingAction],
    root: &Path,
    offline: bool,
    mut context: impl FnMut() -> crate::output::Context,
) -> Result<()> {
    // Initial identity validation and each predicted hash check use fresh local declarations.
    let first = &actions
        .first()
        .context("empty repository batch")?
        .parts()
        .1
        .target;
    identity::validate_repo_target(first)?;
    execute(actions, identity::load_repo_declaration, |args| {
        super::dispatch::run(args, root, offline, &context())
    })
}
#[cfg(test)]
#[path = "repo_batch_tests.rs"]
mod tests;
