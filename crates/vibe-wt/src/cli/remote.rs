//! Single-remote CLI operations and display-only URL filtering.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::dispatch::print_json;
use crate::{
    WtError, WtResult,
    display::{DisplayPolicy, safe_text},
    git_client::{
        FetchOptions, PullMode, PullOptions, PushRemoteOptions, fetch_remote, pull_remote,
        push_remote,
    },
};
use std::path::Path;

/// Fetch a single remote, pruning by default.
/// ```
/// use vibe_wt::cli::FetchArgs;
/// let args = FetchArgs { remote: None, no_prune: false, dry_run: true };
/// assert!(!args.no_prune);
/// ```
#[derive(clap::Args, Debug, Clone)]
pub struct FetchArgs {
    /// Remote name (defaults to the configured remote or origin).
    pub remote: Option<String>,
    /// Keep stale remote-tracking refs.
    #[arg(long)]
    pub no_prune: bool,
    /// Preview without connecting.
    #[arg(long)]
    pub dry_run: bool,
}

/// Fetch and integrate the remote branch.
/// ```
/// use vibe_wt::cli::PullArgs;
/// let args = PullArgs { remote: None, merge: false, rebase: true, dry_run: true };
/// assert!(args.rebase);
/// ```
#[derive(clap::Args, Debug, Clone)]
pub struct PullArgs {
    /// Remote name.
    pub remote: Option<String>,
    /// Merge the remote branch (default).
    #[arg(long, conflicts_with = "rebase")]
    pub merge: bool,
    /// Replay local commits onto the remote branch.
    #[arg(long, conflicts_with = "merge")]
    pub rebase: bool,
    /// Preview without connecting.
    #[arg(long)]
    pub dry_run: bool,
}

/// Publish one branch, optionally with a reviewed lease.
/// ```
/// use clap::Parser;
/// use vibe_wt::cli::{WtCli, WtCommand, RemotePushArgs};
/// let cli = WtCli::try_parse_from(["vwt", "push", "-u"]).unwrap();
/// assert!(matches!(cli.command, WtCommand::Push(RemotePushArgs { set_upstream: true, .. })));
/// ```
#[derive(clap::Args, Debug, Clone)]
pub struct RemotePushArgs {
    /// Remote name.
    pub remote: Option<String>,
    /// Allow a rewrite only against the reviewed remote tip.
    #[arg(long)]
    pub force_with_lease: bool,
    /// Full 40-hex remote tip required for live --force-with-lease.
    #[arg(long)]
    pub expected_oid: Option<String>,
    /// Configure branch tracking on success.
    #[arg(short = 'u', long)]
    pub set_upstream: bool,
    /// Show outgoing commits without connecting.
    #[arg(long)]
    pub dry_run: bool,
}

fn redact_remote_url(raw: &str) -> String {
    let url = raw.split(['?', '#']).next().unwrap_or_default();
    if let Some((scheme, rest)) = url.split_once("://") {
        let end = rest.find('/').unwrap_or(rest.len());
        let host = rest[..end].rsplit('@').next().unwrap_or_default();
        return safe_text(&format!("{scheme}://{host}{}", &rest[end..]));
    }
    if let Some((user, host)) = url.rsplit_once('@')
        && let Some((name, _)) = user.split_once(':')
    {
        return safe_text(&format!("{name}@{host}"));
    }
    safe_text(url)
}

// Git diagnostics can echo transport URLs, including credentials.
fn diagnostic(mut e: WtError) -> WtError {
    let message = match &mut e {
        WtError::Git { stderr, .. } => stderr,
        WtError::InvalidInput { reason, .. } => reason,
        _ => return e,
    };
    *message = message
        .split_whitespace()
        .map(|word| {
            if word.contains("://") || word.contains('@') {
                redact_remote_url(word)
            } else {
                safe_text(word)
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    e
}

fn short_ref(name: &str) -> String {
    safe_text(name.strip_prefix("refs/remotes/").unwrap_or(name))
}

pub(crate) fn fetch(
    path: &Path,
    c: FetchArgs,
    offline: bool,
    policy: DisplayPolicy,
) -> WtResult<()> {
    let mut r = fetch_remote(
        path,
        &FetchOptions {
            remote: c.remote,
            prune: !c.no_prune,
            offline,
            dry_run: c.dry_run,
            ..Default::default()
        },
    )
    .map_err(diagnostic)?;
    r.remote_url = redact_remote_url(&r.remote_url);
    if policy == DisplayPolicy::Json {
        return print_json(&r);
    }
    if policy == DisplayPolicy::Quiet {
        return Ok(());
    }
    let remote = safe_text(&r.remote);
    let n = r.updated_refs.len();
    if r.dry_run {
        println!("Would fetch {remote} ({})", r.remote_url);
    } else if n == 0 {
        println!("Fetched {remote}: up to date");
    } else {
        let noun = if n == 1 { "ref" } else { "refs" };
        println!("Fetched {remote}: {n} {noun} updated");
        for name in r.updated_refs.iter().take(10) {
            println!("  {}", short_ref(name));
        }
        if n > 10 {
            println!("  ... +{} more", n - 10);
        }
    }
    Ok(())
}

pub(crate) fn pull(path: &Path, c: PullArgs, offline: bool, policy: DisplayPolicy) -> WtResult<()> {
    let mode = if c.rebase {
        PullMode::Rebase
    } else {
        PullMode::Merge
    };
    let r = pull_remote(
        path,
        &PullOptions {
            remote: c.remote,
            mode,
            offline,
            dry_run: c.dry_run,
            ..Default::default()
        },
    )
    .map_err(diagnostic)?;
    if policy == DisplayPolicy::Json {
        return print_json(&r);
    }
    if policy == DisplayPolicy::Quiet {
        return Ok(());
    }
    let remote = short_ref(&r.remote_ref);
    let branch = safe_text(&r.branch);
    let mode = if c.rebase { "rebase" } else { "merge" };
    if r.dry_run {
        println!("Would pull {remote} into {branch} ({mode})");
    } else if r.already_up_to_date {
        println!("Already up to date with {remote}");
    } else if r.halted_conflict {
        let files = safe_text(&r.conflict_paths.join(", "));
        let first = r
            .conflict_paths
            .first()
            .map_or_else(|| "<path>".into(), |s| safe_text(s));
        println!("Pull halted on conflict ({mode}): conflict in {files}");
        println!(
            "Resolve: vwt conflicts resolve {first} … · then: vwt conflicts continue · or: vwt conflicts abort"
        );
    } else {
        println!(
            "Pulled {remote} into {branch} ({:.7} → {:.7}, {mode})",
            r.before_oid, r.after_oid
        );
        println!("Undo: vwt undo");
    }
    Ok(())
}

fn validate_lease(c: &RemotePushArgs) -> WtResult<()> {
    let invalid = |reason: &str| WtError::InvalidInput {
        field: "push".into(),
        reason: reason.into(),
    };
    if let Some(oid) = &c.expected_oid {
        if !c.force_with_lease {
            return Err(invalid("--expected-oid requires --force-with-lease"));
        }
        if oid.len() != 40 || !oid.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(invalid("--expected-oid must contain 40 hexadecimal digits"));
        }
    } else if c.force_with_lease && !c.dry_run {
        return Err(invalid(
            "--force-with-lease requires --expected-oid for a live push",
        ));
    }
    Ok(())
}

pub(crate) fn push(
    path: &Path,
    c: RemotePushArgs,
    offline: bool,
    policy: DisplayPolicy,
) -> WtResult<()> {
    validate_lease(&c)?;
    let opts = PushRemoteOptions {
        remote: c.remote,
        force_with_lease: c.force_with_lease,
        expected_remote_oid: c.expected_oid,
        set_upstream: c.set_upstream,
        offline,
        dry_run: c.dry_run,
        ..Default::default()
    };
    let mut r = push_remote(path, &opts).map_err(diagnostic)?;
    r.preview.remote_url = redact_remote_url(&r.preview.remote_url);
    if r.dry_run && opts.expected_remote_oid.is_some() {
        r.before_remote_oid.clone_from(&opts.expected_remote_oid);
    }
    if policy == DisplayPolicy::Json {
        return print_json(&r);
    }
    if policy == DisplayPolicy::Quiet {
        return Ok(());
    }
    let p = &r.preview;
    let branch = safe_text(&p.branch);
    let dest = format!("{}/{branch}", safe_text(&p.remote));
    let force = if r.forced_with_lease {
        " (force-with-lease)"
    } else {
        ""
    };
    let n = r.outgoing_count;
    let noun = if n == 1 { "commit" } else { "commits" };
    if !r.dry_run {
        println!(
            "Pushed {branch} → {dest} ({n} {noun}, {:.7}){force}",
            r.pushed_oid
        );
        return Ok(());
    }
    let upstream = if p.needs_upstream {
        " [new upstream]"
    } else {
        ""
    };
    println!("Would push {branch} → {dest} ({n} {noun}){force}{upstream}");
    for commit in p.outgoing_commits.iter().take(20) {
        println!("  {} {}", commit.short_oid, safe_text(&commit.subject));
    }
    if n > 20 {
        println!("  ... +{} more", n - 20);
    }
    if c.force_with_lease {
        if let Some(oid) = r.before_remote_oid {
            println!("Lease target: {oid:.7}");
        } else {
            println!("Lease target: unavailable (no locally observed remote tip; fetch first)");
        }
    } else if p.needs_force_with_lease {
        println!(
            "Warning: remote {dest} is ahead by {} — fetch/pull first or pass --force-with-lease --expected-oid <oid>",
            p.behind
        );
    }
    Ok(())
}
