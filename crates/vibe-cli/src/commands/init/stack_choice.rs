//! Select a detected stack before initializing a project; never install or activate it.
specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#project-initialization");

use super::detect::{Detection, STACKS};
use crate::{
    cli::InitArgs,
    output::{Context, prompts},
};
use std::path::Path;
use vibe_core::{manifest::Manifest, user_config::UserConfig};

#[derive(Debug, thiserror::Error)]
#[error(
    "{code}: {headline} (violates spec://org.vibevm.core/vibevm/VIBEVM-SPEC#project-initialization; fix: `vibe init --stack <name>` after installing the stack, or `vibe init` without --detect-stack)"
)]
pub(crate) struct StackChoiceRefusal {
    pub(crate) code: &'static str,
    headline: String,
    pub(crate) candidates: Vec<String>,
}

fn select(
    ctx: &Context,
    detection: &Detection,
    interactive: bool,
) -> anyhow::Result<Option<String>> {
    match detection.stacks.as_slice() {
        [stack] => Ok(Some(stack.coordinate.clone())),
        [] if interactive => {
            let names: Vec<_> = STACKS.iter().map(|row| row.name).chain(["no stack"]).collect();
            let picked = ctx.suspend_progress(|| prompts::choose("Stack", &prompts::named(&names), STACKS.len()))?;
            Ok(STACKS.get(picked).map(|row| row.coordinate.to_owned()))
        }
        [] => Err(StackChoiceRefusal {code: "no_stack_detected", candidates: Vec::new(), headline: "no Cargo.toml, package.json, tsconfig.json or go.mod was found at the root or one level below, and an unattended run does not choose a stack".into()}.into()),
        stacks => {
            let names: Vec<_> = stacks.iter().map(|stack| stack.name.as_str()).collect();
            if !interactive {
                let names = names.join(", ");
                return Err(StackChoiceRefusal {
                    code: "ambiguous_stack",
                    headline: format!("several stacks match this project ({names}) and an unattended run does not choose one"),
                    candidates: stacks.iter().map(|stack| stack.coordinate.clone()).collect(),
                }.into());
            }
            let picked = ctx.suspend_progress(|| prompts::choose("Stack", &prompts::named(&names), 0))?;
            Ok(Some(stacks[picked].coordinate.clone()))
        }
    }
}

pub(super) fn run(
    ctx: &Context,
    args: &InitArgs,
    project_path: &Path,
    user_config: &mut UserConfig,
    interactive: bool,
) -> anyhow::Result<()> {
    let root = super::helpers::canonical_no_unc(project_path)?;
    if root.join(Manifest::FILENAME).exists() {
        anyhow::bail!(
            "detect_stack_existing_manifest: `vibe.toml` already exists in this directory; --detect-stack starts a new project and never rewrites an authored manifest (violates spec://org.vibevm.core/vibevm/VIBEVM-SPEC#project-initialization; fix: `vibe init --detect-stack --plan-only`)"
        );
    }
    let detection = super::detect::detect(&root)?;
    let chosen = select(ctx, &detection, interactive)?;
    let created = super::create_project(ctx, args, project_path, user_config, interactive)?;
    if let Some(coordinate) = chosen {
        ctx.hint(&format!("next: vibe install stack:{coordinate}"));
    }
    created.report(ctx)
}
