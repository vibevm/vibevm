#![deny(unsafe_code)]
use crate::{
    RepoContext, WtError, WtResult,
    display::{DisplayPolicy, safe_text},
    git::audit::without_preview_writes,
    git_client::*,
};
use std::{
    io::{self, IsTerminal},
    path::Path,
};

#[derive(Debug, Clone, clap::Args)]
pub struct AcceptArgs {
    /// PATH:N (one-based HEAD-to-worktree U0 hunk), or PATH with --hunk-key.
    pub target: String,
    /// Full HunkKey JSON or hex-encoded JSON.
    #[arg(long)]
    pub hunk_key: Option<String>,
    /// Required for non-interactive immediate commits and their previews.
    #[arg(short, long)]
    pub message: Option<String>,
    #[arg(long, conflicts_with = "verify")]
    pub no_verify: bool,
    #[arg(long)]
    pub verify: bool,
    #[arg(long, conflicts_with = "stage")]
    pub immediate: bool,
    #[arg(long)]
    pub stage: bool,
    /// Preview the action and merge without publishing changes or running hooks.
    #[arg(long)]
    pub dry_run: bool,
}
fn bad(reason: impl ToString) -> WtError {
    WtError::InvalidInput {
        field: "accept".into(),
        reason: reason.to_string(),
    }
}
fn parse(c: &AcceptArgs) -> WtResult<(&str, HunkTarget)> {
    if let Some(raw) = &c.hunk_key {
        let raw = raw.trim();
        let key: HunkKey = if raw.starts_with('{') {
            serde_json::from_str(raw)
        } else {
            if !raw.len().is_multiple_of(2) || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(bad("expected HunkKey JSON or hex-encoded JSON"));
            }
            let bytes = (0..raw.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&raw[i..i + 2], 16).map_err(bad))
                .collect::<WtResult<Vec<_>>>()?;
            serde_json::from_slice(&bytes)
        }
        .map_err(bad)?;
        key.validate()?;
        Ok((&c.target, HunkTarget::Key(key)))
    } else {
        let (path, n) = c
            .target
            .rsplit_once(':')
            .ok_or_else(|| bad("expected PATH:HUNK or PATH --hunk-key KEY"))?;
        Ok((path, HunkTarget::Number(super::staging::positive(n)?)))
    }
}
fn flag(yes: bool, no: bool) -> Option<bool> {
    (yes || no).then_some(yes)
}
pub(super) fn run(
    cwd: &Path,
    c: &AcceptArgs,
    config: Option<&Path>,
    plain: bool,
    policy: DisplayPolicy,
) -> WtResult<()> {
    let (path, target) = parse(c)?;
    let (root, id) = without_preview_writes(|| {
        let repo = RepoContext::discover(cwd)?;
        let root = repo
            .worktree_root
            .as_deref()
            .ok_or_else(|| bad("working tree required"))?;
        Ok::<_, WtError>((root.to_owned(), accept_place(&repo, root)?))
    })?;
    let tty = !plain && io::stdin().is_terminal() && io::stdout().is_terminal();
    let opts = AcceptHunkOptions {
        message: c.message.clone(),
        run_hooks_override: flag(c.verify, c.no_verify),
        immediate_override: flag(c.immediate, c.stage),
        interactive_tty: tty,
        dry_run: c.dry_run,
        user_settings_path: config.map(|p| cwd.join(p)),
    };
    let outcome = accept_hunk(&root, &id, path, &target, &opts)?;
    if policy == DisplayPolicy::Quiet {
        return Ok(());
    }
    if policy == DisplayPolicy::Json {
        let mut v = serde_json::to_value(&outcome).map_err(bad)?;
        let immediate = matches!(outcome, AcceptOutcome::Committed { .. });
        v["accept_commits_immediately"] = immediate.into();
        v["non_tty_requires_message"] = (immediate && !tty && c.message.is_none()).into();
        if !immediate {
            for key in ["message", "message_source", "run_hooks"] {
                v[key] = serde_json::Value::Null;
            }
        }
        return super::dispatch::print_json(&v);
    }
    let path = safe_text(path);
    match outcome {
        AcceptOutcome::Staged {
            hunk_number: n,
            dry_run,
            ..
        } => {
            if dry_run {
                println!("Would stage hunk {n} of {path}")
            } else {
                println!("Staged {path} (hunk {n})")
            }
        }
        AcceptOutcome::Committed {
            hunk_number: n,
            message,
            message_source,
            run_hooks,
            report: r,
            ..
        } => {
            let subject = safe_text(message.lines().next().unwrap_or_default());
            if r.dry_run {
                println!("Would commit hunk {n} of {path}: {subject}");
                println!(
                    "message_source: {}",
                    serde_json::json!(message_source)
                        .as_str()
                        .unwrap_or_default()
                );
                println!("run_hooks: {run_hooks}");
                println!("index_merge: {}", serde_json::json!(r.index_merge));
            } else {
                let oid = r.commit_oid.unwrap_or_default();
                let branch = r
                    .branch
                    .map(|b| format!(" on {}", safe_text(&b)))
                    .unwrap_or_default();
                println!(
                    "Committed {}{branch}: {subject} (1 file, hunk {n})",
                    &oid[..oid.len().min(7)]
                );
                for line in r.hook_output.lines() {
                    println!("{}", safe_text(line));
                }
                println!("Undo: vwt undo");
            }
        }
    }
    Ok(())
}
