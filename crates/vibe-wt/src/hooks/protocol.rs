//! Immutable, versioned parent-to-supervisor message. No config file is consulted here.
use super::{ApprovedHookPlan, HookContext, HookPhase};
use crate::{
    cli::EvalContext,
    error::{WtError, WtResult},
    git::RepoContext,
    template,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{io::Read, path::Path};
pub(super) const MAX: usize = 1024 * 1024;
pub(super) fn invalid(reason: impl Into<String>) -> WtError {
    WtError::InvalidInput {
        field: "hook pipeline".into(),
        reason: reason.into(),
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Step {
    dialect: String,
    raw: String,
    pub command: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<HookPhase>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Envelope {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub switch_reason: Option<String>,
    schema: u32,
    pub common: String,
    pub id: String,
    pub phase: HookPhase,
    pub ctx: HookContext,
    shell: String,
    pub steps: Vec<Step>,
}
fn shell() -> &'static str {
    if cfg!(windows) {
        "cmd.exe:/C:v1"
    } else {
        "sh:-c:v1"
    }
}
fn dialect(raw: &str) -> &'static str {
    if template::is_jinja(raw) {
        "minijinja-3.1/shell-v1"
    } else {
        "legacy-ordered-v1"
    }
}
pub(super) fn is_detachable_post(p: HookPhase) -> bool {
    matches!(
        p,
        HookPhase::PostInit | HookPhase::PostSwitch | HookPhase::PostMerge
    )
}

pub(super) fn validate_post_phases(phases: &[HookPhase]) -> WtResult<()> {
    if phases.is_empty() || phases.iter().any(|&p| !is_detachable_post(p)) {
        return Err(invalid(
            "only post-init, post-switch and post-merge may run as a multi-phase pipeline",
        ));
    }
    Ok(())
}

impl ApprovedHookPlan {
    pub(super) fn active_phases(&self, phases: &[HookPhase]) -> Vec<HookPhase> {
        let mut active = Vec::new();
        for &p in phases {
            if !active.contains(&p) && !self.commands_for(p).is_empty() {
                active.push(p);
            }
        }
        active
    }
}

impl Envelope {
    pub(super) fn freeze_phases(
        plan: &ApprovedHookPlan,
        phases: &[HookPhase],
        ctx: &HookContext,
        common: &Path,
        id: String,
    ) -> WtResult<(Self, String)> {
        validate_post_phases(phases)?;
        let active = plan.active_phases(phases);
        let Some((&first, rest)) = active.split_first() else {
            return Err(invalid("no hook commands to dispatch"));
        };
        let mut env = Self::freeze(plan, first, ctx, common, id)?;
        if rest.is_empty() {
            return Ok((env, first.to_string()));
        }
        for step in &mut env.steps {
            step.phase = Some(first);
        }
        for &p in rest {
            let next = Self::freeze(plan, p, ctx, common, env.id.clone())?;
            for mut step in next.steps {
                step.phase = Some(p);
                env.steps.push(step);
            }
        }
        let label = active
            .into_iter()
            .map(HookPhase::as_str)
            .collect::<Vec<_>>()
            .join("+");
        Ok((env, label))
    }

    pub(super) fn freeze(
        plan: &ApprovedHookPlan,
        phase: HookPhase,
        ctx: &HookContext,
        common: &Path,
        id: String,
    ) -> WtResult<Self> {
        if !matches!(
            phase,
            HookPhase::PostInit | HookPhase::PostSwitch | HookPhase::PostMerge
        ) {
            return Err(invalid(
                "only post-init, post-switch and post-merge may detach",
            ));
        }
        let common = common
            .to_str()
            .ok_or_else(|| invalid("non-UTF8 common directory"))?;
        if plan.repo_key.as_deref() != Some(common) {
            return Err(invalid("repository does not match approval"));
        }
        let vars = template::hook_vars(ctx, phase, Some(common));
        let mut steps = Vec::new();
        for raw in plan.commands_for(phase) {
            let command = template::eval_template(
                raw,
                EvalContext::Hook,
                &vars,
                "approved hooks",
                phase.as_str(),
            )?;
            steps.push(Step {
                dialect: dialect(raw).into(),
                raw: raw.into(),
                command,
                phase: None,
            });
        }
        let env = Self {
            switch_reason: super::current_switch_reason(),
            schema: 1,
            common: common.into(),
            id,
            phase,
            ctx: ctx.clone(),
            shell: shell().into(),
            steps,
        };
        env.verify_identity()?;
        Ok(env)
    }
    fn verify_identity(&self) -> WtResult<()> {
        let wt = &self.ctx.worktree_path;
        let repo = RepoContext::discover(wt)?;
        if repo.git_common_dir != Path::new(&self.common)
            || repo.worktree_root.as_deref() != Some(wt)
            || repo.repo_root != self.ctx.repo_root
            || crate::git::strip_verbatim_prefix(
                &wt.canonicalize().map_err(|e| WtError::io(wt, e))?,
            ) != *wt
        {
            return Err(invalid("repository/worktree identity changed"));
        }
        Ok(())
    }
    pub(super) fn digest(&self) -> WtResult<String> {
        fn frame(h: &mut Sha256, b: &[u8]) {
            h.update((b.len() as u64).to_be_bytes());
            h.update(b);
        }
        let mut h = Sha256::new();
        for b in [
            b"vwt:hook-pipeline".as_slice(),
            &self.schema.to_be_bytes(),
            self.common.as_bytes(),
            self.id.as_bytes(),
            self.phase.as_str().as_bytes(),
            self.shell.as_bytes(),
            &serde_json::to_vec(&self.ctx).map_err(|e| invalid(e.to_string()))?,
        ] {
            frame(&mut h, b);
        }
        for (i, step) in self.steps.iter().enumerate() {
            for bytes in [
                &(i as u64).to_be_bytes()[..],
                step.dialect.as_bytes(),
                step.raw.as_bytes(),
                step.command.as_bytes(),
            ] {
                frame(&mut h, bytes);
            }
            if let Some(p) = step.phase {
                frame(&mut h, p.as_str().as_bytes());
            }
        }
        if let Some(r) = &self.switch_reason {
            frame(&mut h, r.as_bytes());
        }
        Ok(format!("{:x}", h.finalize()))
    }
    pub(super) fn receive(input: impl Read, expected: &str) -> WtResult<Self> {
        let mut b = Vec::new();
        input
            .take(MAX as u64 + 1)
            .read_to_end(&mut b)
            .map_err(|e| WtError::io("pipeline stdin", e))?;
        if b.len() > MAX {
            return Err(invalid("envelope over 1 MiB"));
        }
        let env: Self = serde_json::from_slice(&b).map_err(|e| invalid(e.to_string()))?;
        if env.schema != 1
            || env.shell != shell()
            || env.digest()? != expected
            || !is_detachable_post(env.phase)
            || env
                .steps
                .iter()
                .any(|s| s.phase.is_some_and(|p| !is_detachable_post(p)))
            || env.steps.iter().any(|s| s.dialect != dialect(&s.raw))
        {
            return Err(invalid(
                "envelope digest, dialect, phase or schema mismatch",
            ));
        }
        env.verify_identity()?;
        Ok(env)
    }
}
