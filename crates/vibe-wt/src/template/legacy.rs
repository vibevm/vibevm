//! Legacy token replacements are ordered; inserted later tokens expand too.
use crate::{
    cli::EvalContext,
    config::{TemplateVars, expand_worktree_path, sanitize_branch_name},
};
use serde_json::{Map, Value};
pub(super) fn render(raw: &str, kind: EvalContext, vars: &Map<String, Value>) -> String {
    let text = |key: &str| vars.get(key).and_then(Value::as_str).unwrap_or("");
    let number = |key: &str| {
        vars.get(key)
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
    };
    let branch = text("branch");
    let repo = text("repo");
    let repo_path = text("repo_path");
    if kind == EvalContext::Path {
        return expand_worktree_path(
            raw,
            &TemplateVars {
                branch,
                repo,
                repo_path,
                slot: number("slot"),
            },
        );
    }
    raw.replace("{repo_path}", repo_path)
        .replace("{repo}", repo)
        .replace("{worktree}", text("worktree_path"))
        .replace("{branch_sanitized}", &sanitize_branch_name(branch))
        .replace("{branch}", branch)
        .replace("{target}", text("target"))
        .replace(
            "{slot}",
            &number("slot").map(|v| v.to_string()).unwrap_or_default(),
        )
        .replace(
            "{port_offset}",
            &number("port_offset")
                .map(|v| v.to_string())
                .unwrap_or_default(),
        )
}
