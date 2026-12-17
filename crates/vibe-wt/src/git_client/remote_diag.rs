specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use crate::{WtError, display::safe_text};
use serde::{Deserialize, Serialize};

/// Reason a remote operation could not complete.
/// ```
/// use vibe_wt::git_client::RemoteErrorKind::*;
/// assert_ne!(StaleLease, PushRejectedNonFf);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RemoteErrorKind {
    /// Network disabled by the caller.
    Offline,
    /// Connection or transport deadline failure.
    UnreachableOrTimeout,
    /// Non-interactive credentials or host trust failed.
    AuthNonInteractive,
    /// Missing repository or insufficient access.
    RepoNotFound,
    /// Remote history would be lost.
    PushRejectedNonFf,
    /// The reviewed remote tip changed.
    StaleLease,
    /// Caller stopped the operation.
    Cancelled,
    /// Unknown cause or uncertain delivery.
    Other,
}

/// Display-safe remote diagnostic for CLI and panel consumers.
/// ```
/// use vibe_wt::git_client::RemoteFailureInfo;
/// let _: Option<RemoteFailureInfo> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteFailureInfo {
    /// Classified cause.
    pub kind: RemoteErrorKind,
    /// Fetch, Pull or Push.
    pub operation: String,
    /// Remote label.
    pub remote: String,
    /// English description.
    pub summary_en: String,
    /// Russian description.
    pub summary_ru: String,
    /// Suggested next step.
    pub fix_en: String,
    /// Sanitized transport details.
    pub raw_git_output: String,
}

fn redact_word(word: &str) -> String {
    if !word.contains("://") && !word.contains('@') {
        return word.into();
    }
    let url = word.split(['?', '#']).next().unwrap_or_default();
    if let Some((scheme, rest)) = url.split_once("://") {
        let end = rest.find('/').unwrap_or(rest.len());
        let host = rest[..end].rsplit('@').next().unwrap_or_default();
        return format!("{scheme}://{host}{}", &rest[end..]);
    }
    if let Some((user, host)) = url.rsplit_once('@')
        && let Some((name, _)) = user.split_once(':')
    {
        return format!("{name}@{host}");
    }
    url.into()
}

/// Strip credentials, URL parameters and terminal controls, preserving line breaks.
/// ```
/// use vibe_wt::git_client::redact_remote_diagnostics as clean;
/// assert_eq!(clean("https://u:p@host/a?k=v\nu:p@host:b"), "https://host/a\nu@host:b");
/// ```
pub fn redact_remote_diagnostics(raw: &str) -> String {
    raw.split('\n')
        .map(|line| {
            let text = safe_text(line);
            text.split_inclusive(char::is_whitespace)
                .map(|part| {
                    let word = part.trim_end();
                    redact_word(word) + &part[word.len()..]
                })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Classify transport evidence, never inferring rejection from command flags.
/// ```
/// use vibe_wt::{WtError, git_client::{classify_remote_error, RemoteErrorKind}};
/// let err = WtError::GitTimeout {args:"fetch".into(), timeout_secs:5};
/// assert_eq!(classify_remote_error("Fetch", "origin", &err).kind, RemoteErrorKind::UnreachableOrTimeout);
/// ```
pub fn classify_remote_error(operation: &str, remote: &str, err: &WtError) -> RemoteFailureInfo {
    use RemoteErrorKind::*;
    let operation = redact_remote_diagnostics(operation);
    let remote = redact_remote_diagnostics(remote);
    let raw_git_output = match err {
        WtError::Git { stderr, .. } => redact_remote_diagnostics(stderr),
        WtError::MergePrecondition { reason }
        | WtError::InvalidInput { reason, .. }
        | WtError::SafetyGate { reason, .. } => redact_remote_diagnostics(reason),
        _ => redact_remote_diagnostics(&err.to_string()),
    };
    let text = raw_git_output.to_ascii_lowercase();
    let has = |patterns: &[&str]| patterns.iter().any(|s| text.contains(s));
    let (kind, en, ru, fix) = match err {
        WtError::MergePrecondition { reason } if reason.contains("result uncertain") => (
            Other,
            "Push result uncertain — run Fetch and reconcile before retrying",
            "Результат Push неизвестен — выполните Fetch и сверьте изменения перед повторной отправкой",
            "Run vwt fetch and reconcile remote state before retrying.",
        ),
        WtError::SafetyGate { gate, .. } if gate == "offline" => (
            Offline,
            "vwt is running with --offline",
            "vwt запущен с --offline",
            "Run the command without --offline.",
        ),
        WtError::SafetyGate { gate, .. } if gate == "remote-cancelled" => (
            Cancelled,
            "cancelled",
            "отменено",
            "Run the command again when ready.",
        ),
        _ if matches!(err, WtError::GitTimeout { .. })
            || has(&[
                "unreachable",
                "could not resolve host",
                "could not resolve hostname",
                "connection refused",
                "timed out",
                "failed to connect",
                "could not connect to server",
            ]) =>
        {
            (
                UnreachableOrTimeout,
                "server unreachable or timed out",
                "сервер недоступен или истекло время ожидания",
                "Check network connectivity and remote address, then retry.",
            )
        }
        _ if has(&[
            "publickey",
            "host key verification failed",
            "authentication failed",
            "could not read username",
            "could not read password",
            "terminal prompts disabled",
            "batchmode",
        ]) =>
        {
            (
                AuthNonInteractive,
                "authentication failed — vwt runs without password prompts; configure ssh-agent or git credential helper",
                "отказ в доступе — vwt работает без запросов пароля; настройте ssh-agent или credential helper",
                "Load your key in ssh-agent or configure a git credential helper, then retry.",
            )
        }
        _ if has(&[
            "not found",
            "does not appear to be a git repository",
            "could not read from remote repository",
        ]) =>
        {
            (
                RepoNotFound,
                "repository not found",
                "репозиторий не найден",
                "Verify the remote URL and your repository access.",
            )
        }
        _ if has(&["stale info", "stale lease"])
            || (has(&["rejected"]) && has(&["stale", "force-with-lease"]))
            || (has(&["cannot lock ref"]) && has(&["expected", "lease mismatch"])) =>
        {
            (
                StaleLease,
                "remote changed since preview — Fetch and review again",
                "сервер обновился после просмотра — выполните Fetch и проверьте заново",
                "Run vwt fetch, review outgoing changes with vwt push --dry-run, then push again.",
            )
        }
        _ if has(&["non-fast-forward", "fetch first", "[rejected]"]) => (
            PushRejectedNonFf,
            "non-fast-forward push refused: remote has new commits — Pull first, then push",
            "отправка отклонена (non-fast-forward): на сервере есть новые коммиты — сначала выполните Pull, затем Push",
            "Run vwt pull first, then push again (or use --force-with-lease --expected-oid if rewriting history).",
        ),
        _ => {
            let line = raw_git_output
                .lines()
                .map(str::trim)
                .find(|s| !s.is_empty())
                .unwrap_or("Remote operation failed");
            (
                Other,
                line,
                line,
                "Inspect the Git output and remote state.",
            )
        }
    };
    RemoteFailureInfo {
        kind,
        operation,
        remote,
        summary_en: en.into(),
        summary_ru: ru.into(),
        fix_en: fix.into(),
        raw_git_output,
    }
}
