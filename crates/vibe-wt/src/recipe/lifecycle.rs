#![deny(unsafe_code)]
use super::{
    dispatch::{Failure, ScriptPlan, Selection},
    *,
};
use crate::{RepoContext, WtEnv};
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Setup,
    Init,
    Refresh,
    Archive,
}
/// Run approved commands synchronously through the same renderer and launch seam as worktree hooks.
pub fn execute(root: &Path, env: &WtEnv, generation: &str, through: Phase) -> Result<(), Failure> {
    use crate::{
        config::{ApprovalsStore, HooksConfig},
        hooks::{HookContext, HookPhase, HookPlan},
    };
    let repo = RepoContext::discover(root)?;
    let key = repo
        .git_common_dir
        .to_str()
        .ok_or_else(|| invalid("workspace identity"))?;
    let ctx = HookContext {
        repo: repo.repo_name.clone(),
        repo_root: repo.repo_root.clone(),
        worktree_path: root.into(),
        branch: repo.git_checked(root, &["rev-parse", "--abbrev-ref", "HEAD"])?,
        target_branch: None,
        slot: None,
        port_offset: None,
    };
    run_phases(root, env, generation, through, |index, _, script| {
        let store = ApprovalsStore::load(
            &env.approvals_path()
                .ok_or_else(|| invalid("no approvals path"))?,
        )?;
        let mut hooks = HooksConfig::default();
        let phase = match index {
            0 => {
                hooks.pre_init.push(script.into());
                HookPhase::PreInit
            }
            1 => {
                hooks.post_init.push(script.into());
                HookPhase::PostInit
            }
            2 => {
                hooks.post_switch.push(script.into());
                HookPhase::PostSwitch
            }
            _ => {
                hooks.pre_remove.push(script.into());
                HookPhase::PreRemove
            }
        };
        HookPlan::from_hooks(key, &hooks, &[phase])
            .approve(&store, false, false)?
            .run_phase_foreground(phase, &ctx)?;
        Ok(())
    })
}
/// A generation belongs to one workspace. Preflight every requested phase before launching any.
/// A pending record survives crashes and errors; explicit recovery uses a fresh generation.
pub fn run(
    root: &Path,
    env: &WtEnv,
    generation: &str,
    through: Phase,
    mut launch: impl FnMut(&Path, &str) -> WtResult<()>,
) -> Result<(), Failure> {
    run_phases(root, env, generation, through, |_, p, s| launch(p, s))
}
fn run_phases(
    root: &Path,
    env: &WtEnv,
    generation: &str,
    through: Phase,
    mut launch: impl FnMut(usize, &Path, &str) -> WtResult<()>,
) -> Result<(), Failure> {
    if generation.is_empty() {
        return Err(invalid("missing workspace generation").into());
    }
    let repo = RepoContext::discover(root)?;
    let key = digest(
        &serde_json::to_vec(&(
            root.to_str().ok_or_else(|| invalid("workspace path"))?,
            generation,
        ))
        .unwrap(),
    );
    let path = repo
        .git_common_dir
        .join("vwt/recipe-runs")
        .join(format!("{key}.json"));
    let _lock = storage::lock(&path)?;
    let mut old = storage::read(&path, LIMIT)?;
    let mut done: usize = match old.as_deref() {
        None => 0,
        Some(text) => serde_json::from_str(text)
            .map_err(|_| invalid("phase incomplete; explicit recovery required"))?,
    };
    if done > 4 {
        return Err(invalid("invalid phase ledger").into());
    }
    let plans = [
        Selection::Setup,
        Selection::Init,
        Selection::Refresh,
        Selection::Archive,
    ]
    .into_iter()
    .take(through as usize + 1)
    .skip(done)
    .map(|s| ScriptPlan::prepare(root, env, s))
    .collect::<Result<Vec<_>, _>>()?;
    for plan in plans {
        let pending = format!("{{\"pending\":{done}}}");
        storage::atomic(&path, &pending, true, old.as_deref(), LIMIT)?;
        plan.dispatch(env, |p, s| launch(done, p, s))?;
        done += 1;
        let next = done.to_string();
        storage::atomic(&path, &next, true, Some(&pending), LIMIT)?;
        old = Some(next);
    }
    Ok(())
}
