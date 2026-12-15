//! Render a snapshot; template evaluation has no repository, filesystem or process access.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
mod diagnostic;
#[cfg(feature = "jinja")]
mod filters;
#[cfg(feature = "jinja")]
mod jinja;
mod legacy;
mod snapshot;
pub use snapshot::eval_repository_template;

use crate::{
    cli::EvalContext,
    error::{WtError, WtResult},
    hooks::{HookContext, HookPhase},
};
use serde_json::{Map, Value, json};

pub(crate) fn is_jinja(source: &str) -> bool {
    source
        .as_bytes()
        .windows(2)
        .any(|p| matches!(p, b"{{" | b"{%" | b"{#"))
}

/// Evaluate once in the specified dialect. `variables` is an explicit JSON object: absent
/// optional values should be omitted. Names include `branch`, `worktree_path`, `worktree_name`,
/// `commit`, `short_commit`, `upstream`, `repo`, `repo_path`, `owner`, `remote_repo`,
/// `primary_worktree_path`, `default_branch`, `remote`, `remote_url`, `cwd`, `base`, `target`,
/// `pr_number`, `pr_url`, `hook_type`, `hook_name`, `vars`, `slot`, `port_offset`, `link_mode`,
/// `agent`, `repo_root` and `git_common_dir`. Never pass environment variables or credentials.
/// `layer` and `key` describe provenance; offsets in errors refer to the decoded template.
///
/// ```
/// use vibe_wt::{cli::EvalContext,template::eval_template};
/// let vars = serde_json::json!({"branch":"main", "repo":"project"});
/// assert_eq!(eval_template("{repo}/{branch}", EvalContext::Path, &vars,"CLI","template")?,"project/main");
/// # Ok::<(), vibe_wt::error::WtError>(())
/// ```
pub fn eval_template(
    source: &str,
    context: EvalContext,
    variables: &Value,
    layer: &str,
    key: &str,
) -> WtResult<String> {
    let vars = variables.as_object().ok_or_else(|| WtError::InvalidInput {
        field: "variables".into(),
        reason: "expected an object".into(),
    })?;
    if !is_jinja(source) {
        return Ok(legacy::render(source, context, vars));
    }
    #[cfg(feature = "jinja")]
    {
        jinja::render(source, context, vars, layer, key)
    }
    #[cfg(not(feature = "jinja"))]
    {
        let _ = (layer, key);
        Err(WtError::FeatureUnavailable {
            feature: "jinja",
            action: "template evaluation",
            hint: "build vwt with --features jinja or use single-brace legacy tokens",
        })
    }
}

pub(crate) fn hook_vars(ctx: &HookContext, phase: HookPhase, common: Option<&str>) -> Value {
    let mut vars = Map::from_iter([
        ("branch".into(), json!(ctx.branch)),
        ("repo".into(), json!(ctx.repo)),
        ("repo_path".into(), json!(ctx.repo_root.to_string_lossy())),
        ("repo_root".into(), json!(ctx.repo_root.to_string_lossy())),
        (
            "worktree_path".into(),
            json!(ctx.worktree_path.to_string_lossy()),
        ),
        ("cwd".into(), json!(ctx.worktree_path.to_string_lossy())),
        ("hook_type".into(), json!(phase.as_str())),
        ("vars".into(), json!({})),
    ]);
    for (key, val) in [
        ("slot", json!(ctx.slot)),
        ("port_offset", json!(ctx.port_offset)),
        ("target", json!(ctx.target_branch)),
        ("git_common_dir", json!(common)),
        (
            "worktree_name",
            json!(ctx.worktree_path.file_name().map(|n| n.to_string_lossy())),
        ),
    ] {
        if !val.is_null() {
            vars.insert(key.into(), val);
        }
    }
    if let Some(reason) = crate::hooks::current_switch_reason() {
        vars.insert("switch_reason".into(), json!(reason));
    }
    Value::Object(vars)
}
