#![deny(unsafe_code)]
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

use crate::git_client::{
    RemoteErrorKind::*, classify_remote_error, redact_remote_diagnostics as clean,
};

fn diagnostic(mut e: WtError, policy: DisplayPolicy, op: &str, remote: Option<&str>) -> WtError {
    match &mut e {
        WtError::Git { args, stderr, .. } => {
            *args = clean(args);
            *stderr = clean(stderr);
        }
        WtError::GitTimeout { args, .. } => *args = clean(args),
        WtError::MergePrecondition { reason } => *reason = clean(reason),
        WtError::InvalidInput { field, reason } => {
            *field = clean(field);
            *reason = clean(reason);
            return e;
        }
        WtError::SafetyGate { reason, .. } => {
            *reason = clean(reason);
            return e;
        }
        _ => return e,
    }
    if policy == DisplayPolicy::Json {
        return e;
    }
    let info = classify_remote_error(op, remote.unwrap_or("origin"), &e);
    let gate = match info.kind {
        AuthNonInteractive => "remote-auth",
        UnreachableOrTimeout => "remote-unreachable",
        RepoNotFound => "remote-not-found",
        PushRejectedNonFf => "push-rejected",
        StaleLease => "push-stale-lease",
        Other if matches!(&e, WtError::MergePrecondition { reason } if reason.contains("result uncertain")) => {
            "push-uncertain"
        }
        _ => return e,
    };
    WtError::SafetyGate {
        gate: gate.into(),
        path: info.remote.into(),
        reason: if gate == "push-uncertain" {
            info.raw_git_output
        } else {
            info.summary_en
        },
    }
}

#[test]
fn remote_policy_preserves_original_json_error_variants() {
    let url = "https://u:s3cr3t@host/path?tok=secret#frag";
    let failure = || WtError::MergePrecondition {
        reason: format!(
            "authentication failed {url}\nresult uncertain; retained refs/vwt/backup/main"
        ),
    };
    let json = diagnostic(failure(), DisplayPolicy::Json, "Push", Some(url));
    let WtError::MergePrecondition { reason } = json else {
        panic!("{json}")
    };
    assert_eq!(
        reason,
        "authentication failed https://host/path\nresult uncertain; retained refs/vwt/backup/main"
    );
    let human = diagnostic(failure(), DisplayPolicy::Quiet, "Push", Some(url));
    assert!(
        matches!(&human, WtError::SafetyGate {gate,path,reason} if gate == "push-uncertain" && path == Path::new("https://host/path") && !reason.contains("s3cr3t"))
    );
    let git = WtError::Git {
        args: url.into(),
        stderr: url.into(),
        code: Some(128),
    };
    assert!(
        matches!(diagnostic(git, DisplayPolicy::Json, "Fetch", None), WtError::Git {args,stderr,code:Some(128)} if args == "https://host/path" && stderr == args)
    );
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
            remote: c.remote.clone(),
            prune: !c.no_prune,
            offline,
            dry_run: c.dry_run,
            ..Default::default()
        },
    )
    .map_err(|e| diagnostic(e, policy, "Fetch", c.remote.as_deref()))?;
    r.remote_url = clean(&r.remote_url);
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
            remote: c.remote.clone(),
            mode,
            offline,
            dry_run: c.dry_run,
            ..Default::default()
        },
    )
    .map_err(|e| diagnostic(e, policy, "Pull", c.remote.as_deref()))?;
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
        if let Some(mut h) = crate::display::human(policy) {
            h.paragraph(
                "",
                &format!("Pull halted ({mode}): conflicts in {files}"),
                2,
            );
            h.paragraph("Resolve: ",&format!("`vwt conflicts resolve {first}` then `vwt conflicts continue`, or `vwt conflicts abort`"),9);
            return Ok(());
        }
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
    let mut r = push_remote(path, &opts)
        .map_err(|e| diagnostic(e, policy, "Push", opts.remote.as_deref()))?;
    r.preview.remote_url = clean(&r.preview.remote_url);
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
