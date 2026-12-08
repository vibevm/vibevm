specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use super::{Cache, Family, now};
use crate::git::RepoContext;
use std::time::Duration;
/// Compute an immutable Git fact for two exact commit OIDs (base, head). Boolean families
/// return booleans; divergence returns `{ahead,behind}` and diffstat returns line and binary counts.
/// Invalid OIDs, missing objects and failed commands yield unknown, never a cached negative.
/// ```
/// let _ = vibe_wt::cache::git_fact;
/// ```
pub fn git_fact(
    repo: &RepoContext,
    kind: Family,
    base: &str,
    head: &str,
) -> Option<serde_json::Value> {
    use serde_json::json;
    if ![base, head]
        .iter()
        .all(|s| matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit()))
        || matches!(kind, Family::DiskUsage | Family::CiStatus)
    {
        return None;
    }
    let (a, b) = if matches!(kind, Family::MergeTreeConflicts | Family::SameTree) && head < base {
        (head, base)
    } else {
        (base, head)
    };
    let sensitive = matches!(kind, Family::MergeTreeConflicts | Family::Diffstat);
    // Hash the effective config and local attributes without storing either (config may contain credentials).
    let config = if sensitive {
        repo.git(&repo.git_common_dir, &["config", "--null", "--list"])
            .ok()
            .filter(|v| v.success)
            .map(|v| v.stdout)
    } else {
        Some(Vec::new())
    };
    let attrs = repo.git_common_dir.join("info/attributes");
    let attributes = if sensitive && attrs.exists() {
        super::bounded(&attrs, 65536)
    } else {
        Some(Vec::new())
    };
    let key = [
        b"git-fact-v1".as_slice(),
        a.as_bytes(),
        b.as_bytes(),
        config.as_deref().unwrap_or_default(),
        attributes.as_deref().unwrap_or_default(),
    ];
    let cache = Cache::new(&repo.git_common_dir);
    let persist = config.is_some()
        && attributes.is_some()
        && !repo.git_common_dir.join("shallow").exists()
        && !repo.git_common_dir.join("info/grafts").exists();
    if persist && let Some((v, _, _)) = cache.get(kind, &key, now()) {
        return Some(v);
    }
    let run = |args: &[&str]| {
        let mut full = vec!["--no-replace-objects"];
        full.extend(args);
        crate::git::run_git_with_timeout(
            &repo.git_common_dir,
            &full,
            Duration::from_secs(8),
            &[],
            Some(&repo.audit),
        )
        .ok()
    };
    let checked = |args: &[&str]| run(args).filter(|v| v.success).map(|v| v.stdout_trimmed());
    let range = format!("{base}...{head}");
    let v = match kind {
        Family::IsAncestor => json!(match run(&["merge-base", "--is-ancestor", base, head])?
            .status_code?
        {
            0 => true,
            1 => false,
            _ => return None,
        }),
        Family::HasAddedChanges => json!(match run(&[
            "diff",
            "--quiet",
            "--no-ext-diff",
            "--no-textconv",
            &range,
            "--"
        ])?
        .status_code?
        {
            0 => false,
            1 => true,
            _ => return None,
        }),
        Family::SameTree => json!(
            checked(&["rev-parse", "--verify", &format!("{a}^{{tree}}")])?
                == checked(&["rev-parse", "--verify", &format!("{b}^{{tree}}")])?
        ),
        Family::AheadBehind => {
            let s = checked(&["rev-list", "--count", "--left-right", &range])?;
            let mut p = s.split_whitespace();
            json!({"behind":p.next()?.parse::<usize>().ok()?,"ahead":p.next()?.parse::<usize>().ok()?})
        }
        Family::MergeTreeConflicts => json!(match run(&["merge-tree", "--write-tree", a, b])?
            .status_code?
        {
            0 => false,
            1 => true,
            _ => return None,
        }),
        Family::Diffstat => {
            let s = checked(&[
                "diff",
                "--numstat",
                "--no-ext-diff",
                "--no-textconv",
                &range,
                "--",
            ])?;
            let (mut added, mut deleted, mut binary) = (0u64, 0u64, 0u64);
            for line in s.lines() {
                let mut p = line.split('\t');
                let (a, b) = (p.next()?, p.next()?);
                if a == "-" && b == "-" {
                    binary += 1;
                } else {
                    added = added.checked_add(a.parse().ok()?)?;
                    deleted = deleted.checked_add(b.parse().ok()?)?;
                }
            }
            json!({"added":added,"deleted":deleted,"binary_files":binary})
        }
        _ => return None,
    };
    // Config-sensitive computations are partitioned by a fresh hash of repo config/attributes.
    if persist {
        cache.put(kind, &key, now(), &v);
    }
    Some(v)
}
