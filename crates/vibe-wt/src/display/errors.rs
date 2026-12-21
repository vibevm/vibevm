#![deny(unsafe_code)]
use super::safe_text;
use crate::{WtError, ops_inspect::quote_arg_str};
use std::path::Path;

pub(crate) fn format_exit_code(code: Option<i32>) -> String {
    code.map_or_else(|| "terminated by signal".into(), |c| format!("exit {c}"))
}
fn is_json_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
}
pub(crate) fn sanitize_legacy_exit_text(text: &str) -> String {
    let mut s = strip_spec_uris(text);
    s = s.replace("(exit None)", "(terminated by signal)");
    let mut offset = 0;
    while let Some(start) = s[offset..].find("(exit Some(").map(|i| offset + i) {
        let digits = start + "(exit Some(".len();
        let number = &s[digits..];
        let sign = usize::from(number.starts_with('-'));
        let count = number[sign..]
            .bytes()
            .take_while(u8::is_ascii_digit)
            .count();
        let end = digits + sign + count;
        if count > 0 && s[end..].starts_with("))") {
            let replacement = format!("(exit {})", &s[digits..end]);
            s.replace_range(start..end + 2, &replacement);
            offset = start + replacement.len();
        } else {
            offset = digits;
        }
    }
    s
}

/// Remove internal requirement links without flattening diagnostics.
/// ```
/// assert_eq!(vibe_wt::display::strip_spec_uris("wt1 (spec://x)"),"wt1");
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn strip_spec_uris(mut text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    while let Some((before, rest)) = text.split_once("spec://") {
        let end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, ')' | ']' | '`' | '"' | '\'' | ';'))
            .unwrap_or(rest.len());
        text = &rest[end..];
        if let (Some(prefix), Some(after)) = (before.strip_suffix('('), text.strip_prefix(')')) {
            out.push_str(prefix.strip_suffix(' ').unwrap_or(prefix));
            text = after;
        } else {
            out.push_str(before);
        }
    }
    out.push_str(text);
    out
}
fn clean_inline(s: &str) -> String {
    safe_text(&strip_spec_uris(s))
}
fn clean_multiline(s: &str) -> String {
    strip_spec_uris(s)
        .split('\n')
        .map(safe_text)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Show a deadline without relying on the local timezone.
/// ```
/// assert_eq!(vibe_wt::display::format_utc_deadline(0),"1970-01-01 00:00 UTC");
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn format_utc_deadline(epoch_secs: u64) -> String {
    i64::try_from(epoch_secs)
        .ok()
        .and_then(|secs| chrono::DateTime::from_timestamp(secs, 0))
        .map_or_else(
            || "unknown time".into(),
            |dt| dt.format("%Y-%m-%d %H:%M UTC").to_string(),
        )
}
/// Render the age and absolute start time of a lease.
/// ```
/// assert!(vibe_wt::display::format_lease_since_at(1,3601).starts_with("1h 0m ago"));
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn format_lease_since_at(acquired_epoch_secs: u64, now_epoch_secs: u64) -> String {
    if acquired_epoch_secs == 0 {
        return "unknown time".into();
    }
    let age = match now_epoch_secs.saturating_sub(acquired_epoch_secs) / 60 {
        0 => "just now".into(),
        m @ 1..60 => format!("{m}m ago"),
        m @ 60..1440 => format!("{}h {}m ago", m / 60, m % 60),
        m => format!("{}d ago", m / 1440),
    };
    format!("{age} ({})", format_utc_deadline(acquired_epoch_secs))
}
/// Format a lease relative to now.
/// ```
/// assert_eq!(vibe_wt::display::format_lease_since(0),"unknown time");
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn format_lease_since(acquired_epoch_secs: u64) -> String {
    format_lease_since_at(
        acquired_epoch_secs,
        chrono::Utc::now().timestamp().max(0) as u64,
    )
}

fn message(what: &str, why: &str, fix: &str) -> String {
    format!(
        "{}\n  Why: {}\n  Fix: {}",
        clean_inline(what),
        clean_multiline(why),
        clean_inline(fix)
    )
}
/// Explain the failure and suggest a remedy, without internal citations.
/// ```
/// assert!(vibe_wt::display::format_user_error(&vibe_wt::WtError::NoSwitchHistory).contains("Fix:"));
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn format_user_error(err: &WtError) -> String {
    explain(err, message)
}
pub(super) fn explain<T>(err: &WtError, message: fn(&str, &str, &str) -> T) -> T {
    use WtError::*;
    match err {
        IndexMergeConflict { report } => message(
            "cannot preserve staged changes",
            &report.to_string(),
            "unstage conflicting changes or adjust selection",
        ),
        AcceptMessageRequired => message(
            "Nothing committed; index unchanged",
            "immediate accept outside a terminal requires an explicit commit message",
            r#"add -m "<message>" or run in a terminal"#,
        ),
        GitIndexLocked { path } => message(
            "cannot modify Git index (index is locked by another Git process)",
            &format!("{} is busy", path.display()),
            "wait for Git to finish; if no Git process is running, remove the stale lock file",
        ),
        WorktreeLeased {
            worktree,
            agent,
            pid,
            since,
            remedy,
        } => {
            let time = since
                .parse()
                .map(format_lease_since)
                .unwrap_or_else(|_| since.clone());
            message(
                &format!("cannot modify `{worktree}`"),
                &format!("leased by agent `{agent}` (pid {pid}, since {time})"),
                remedy,
            )
        }
        IncomingSymlinkBorrowers {
            target,
            borrowers,
            remedy,
        } => message(
            &format!("cannot remove `{target}`"),
            &format!(
                "other worktrees hold symlinks here: {}",
                clean_inline(borrowers)
            ),
            remedy,
        ),
        FeatureUnavailable {
            feature,
            action,
            hint,
        } => message(&format!("{action} unavailable"), feature, hint),
        Io { path, source } => message(
            &format!("cannot access `{}`", path.display()),
            &source.to_string(),
            "check permissions, path and free disk space",
        ),
        Git { args, stderr, code } => message(
            &format!("`git {args}` failed ({})", format_exit_code(*code)),
            stderr,
            "inspect `git status` and retry the Git command",
        ),
        GitTimeout { args, timeout_secs } => message(
            &format!("`git {args}` timed out"),
            &format!("no result within {timeout_secs}s"),
            "check remote connectivity and retry",
        ),
        NotAGitRepo { path } => message(
            "cannot find repository",
            &format!("`{}` is not a Git repository", path.display()),
            "run `cd <repo>` first",
        ),
        InvalidBranchName { name, reason } => message(
            &format!("invalid branch `{name}`"),
            reason,
            "run `git check-ref-format --branch <name>` to check a different name",
        ),
        LivingChildren {
            target,
            children,
            reparent_to,
        } => message(
            &format!("cannot remove `{target}` because it has living children ({children})"),
            "dependent child worktrees still attach to this parent",
            &format!(
                "pass `--reparent` to attach them to `{reparent_to}`, or `--recursive` to remove the whole subtree"
            ),
        ),
        ConfigParse { path, message: m } => message(
            &format!("cannot parse `{}`", path.display()),
            m,
            if is_json_path(path) {
                "inspect or repair the JSON state file, or run `vwt doctor`"
            } else {
                "correct the TOML syntax"
            },
        ),
        ConfigSerialize { path, message: m } => message(
            &format!("cannot serialize `{}`", path.display()),
            m,
            if is_json_path(path) {
                "check that all values are valid JSON"
            } else {
                "check that all values are valid TOML"
            },
        ),
        ApprovalWildcardRejected { repo_key } => message(
            &format!("cannot approve `{repo_key}`"),
            "wildcard approval is not permitted",
            "run `vwt hooks approve` for an exact repository",
        ),
        PathOverlap {
            candidate,
            existing,
        } => message(
            &format!("cannot use `{}`", candidate.display()),
            &format!("overlaps `{}`", existing.display()),
            "choose a non-overlapping folder with `--path <dir>`",
        ),
        Link(e) => message(
            "cannot hydrate worktree",
            &e.to_string(),
            "set `mode = \"copy\"` in `.vwt.toml`",
        ),
        SlotLock { path, source } => message(
            &format!("cannot lock `{}`", path.display()),
            &source.to_string(),
            "check directory permissions and wait for other slot operations to finish",
        ),
        InvalidInput { field, reason } if field == "undo" => message(
            "cannot undo operation",
            reason,
            "run `vwt undo --list` and `vwt status` to inspect conflicting changes",
        ),
        InvalidInput { field, reason } => message(
            &format!("invalid `{field}`"),
            reason,
            "check the value against `vwt --help`",
        ),
        HookApprovalRequired {
            repo_key,
            phase,
            commands,
        } => message(
            &format!("cannot run {phase} hooks for `{repo_key}`"),
            &format!("unapproved commands: {}", commands.join(", ")),
            "review and run `vwt hooks approve` or pass `--yes` for one run",
        ),
        HookFailed {
            phase,
            command,
            code,
        } => message(
            &format!("{phase} hook `{command}` failed"),
            &format_exit_code(*code),
            "inspect hook output and `.vwt.toml`",
        ),
        SafetyGate { gate, path, reason } => gate_message(gate, path, reason, message),
        DirtyWorktree { path, detail } => message(
            &format!("worktree `{}` has uncommitted changes", path.display()),
            &format!("modified or untracked: {detail}"),
            "commit or stash changes, or pass `--force` to record a `refs/vwt/backup/<branch>/<ts>` safety commit",
        ),
        MergePrecondition { reason } => message(
            "cannot merge",
            reason,
            "check `git status`, resolve the issue and retry `vwt merge`",
        ),
        TargetSyncFailed {
            target,
            old_oid,
            rollback_ok,
            detail,
        } => message(
            &format!("cannot sync `{target}` after advancing from {old_oid}"),
            &format!("{detail} (rollback_ok={rollback_ok})"),
            "inspect `git status` in the target worktree",
        ),
        WorktreeNotFound { query } => {
            let mut fix = String::from("run `vwt list` to inspect open worktrees");
            if !query.starts_with("id:")
                && !query.starts_with("path:")
                && !query.starts_with('.')
                && !Path::new(query).is_absolute()
                && !crate::is_node_id_token(query)
                && crate::git::validate_branch_name(query).is_ok()
            {
                fix.push_str(&format!(
                    ", or `vwt switch -c {}` to create a new branch worktree",
                    quote_arg_str(query)
                ));
            }
            message(
                &format!("cannot find `{query}`"),
                "no open worktree or local branch matches",
                &fix,
            )
        }
        NoSwitchHistory => message(
            "cannot switch back",
            "no previous worktree recorded",
            "run `vwt switch` to pick a worktree first",
        ),
        TrashLock { path, source } => message(
            &format!("cannot lock trash at `{}`", path.display()),
            &source.to_string(),
            "wait for trash cleanup to finish and retry",
        ),
        CommandExit { command, code } => message(
            &format!("`{command}` failed"),
            &format_exit_code(*code),
            "inspect the command output before retrying",
        ),
        BranchNotCheckedOut { branch } => {
            let b = quote_arg_str(branch);
            message(
                &format!("branch `{branch}` exists locally"),
                "it has no open worktree folder",
                &format!(
                    "run `vwt switch {b}` to open it, `git branch -d {b}` (or `git branch -D {b}`) to delete it, or `vwt list` to inspect open worktrees"
                ),
            )
        }
        WorktreePathOccupied {
            requested_branch,
            path,
            occupant_branch,
        } => message(
            &format!("cannot open `{requested_branch}` at `{}`", path.display()),
            &format!(
                "folder occupied by a worktree on `{}`",
                occupant_branch.as_deref().unwrap_or("detached HEAD")
            ),
            &format!(
                "run `vwt switch {} --path <dir>` or `vwt relocate {} --reapply-template`",
                quote_arg_str(requested_branch),
                quote_arg_str(&path.to_string_lossy())
            ),
        ),
    }
}

fn gate_message<T>(gate: &str, path: &Path, reason: &str, message: fn(&str, &str, &str) -> T) -> T {
    let (what, fix) = match gate {
        "sibling-worktree" => {
            let (verb, detail) = reason
                .strip_prefix("verb=")
                .and_then(|s| s.split_once(" "))
                .unwrap_or(("modify", reason));
            let (branch, place) = detail
                .strip_prefix("branch=")
                .and_then(|s| s.split_once(" place="))
                .unwrap_or(("this branch", "another worktree"));
            return message(
                &format!(
                    "Cannot {verb} {branch}: it is also open in {place} ({}).",
                    path.display()
                ),
                "Changing the branch here would leave the other checkout out of sync.",
                &format!("Run the command there, or switch {place} to another branch first."),
            );
        }
        "offline" => {
            let op = reason
                .split_whitespace()
                .next()
                .filter(|v| matches!(*v, "fetch" | "pull" | "push"))
                .unwrap_or("contact remote");
            return message(
                &format!("Cannot {op}: vwt is running with --offline."),
                reason,
                "Run the command without --offline.",
            );
        }
        "preview-no-network" => (
            "Cannot contact remote during a read-only preview.",
            "Run the command without --dry-run to contact the remote.",
        ),
        "remote-cancelled" => (
            "Remote operation was cancelled.",
            "Run the command again when you are ready.",
        ),
        "git-index-locked" => (
            "Cannot update Git index: lock file already exists.",
            "Wait for active Git commands to finish, or remove the stale index.lock file and retry.",
        ),
        g if g.starts_with("shelf-") || g == "interrupted-shelf-capture-modified" => (
            "Cannot complete shelf operation.",
            "Inspect vwt shelf list and retry.",
        ),
        "remote-auth" => (
            "Authentication failed for remote operation.",
            "Load your key in ssh-agent or configure a git credential helper, then retry.",
        ),
        "remote-unreachable" => (
            "Remote server is unreachable or timed out.",
            "Check network connectivity and remote address, then retry.",
        ),
        "remote-not-found" => (
            "Remote repository was not found.",
            "Verify the remote URL and repository access.",
        ),
        "push-rejected" => {
            return message(
                "Push rejected: remote has new commits.",
                "non-fast-forward push refused",
                "Pull first, then push (or use --force-with-lease --expected-oid when rewriting history).",
            );
        }
        "push-stale-lease" => (
            "Force push rejected: remote changed since preview.",
            "Run vwt fetch, review with vwt push --dry-run, then push again.",
        ),
        "push-uncertain" => (
            "Push result uncertain: transport failed after starting push.",
            "Run vwt fetch and inspect remote state before retrying.",
        ),
        _ => {
            return message(
                &format!("`{gate}` blocked operation on `{}`", path.display()),
                reason,
                "resolve the reported condition before retrying",
            );
        }
    };
    message(
        what,
        &crate::git_client::redact_remote_diagnostics(reason),
        fix,
    )
}
