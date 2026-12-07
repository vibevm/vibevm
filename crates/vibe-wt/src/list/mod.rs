//! Progressive worktree list. Human progress goes to stderr, never into the JSON result.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
mod collect;
mod disk;
mod render;
mod statusline;
use crate::{
    cli::{ListArgs, ListSort},
    display::DisplayPolicy,
    env::WtEnv,
    error::{WtError, WtResult},
};
pub use collect::CiSource;
pub use statusline::statusline;
use std::{cmp::Reverse, path::Path};
/// Collect one inventory and return the final single JSON document as data. `ci_source` is
/// provided by the caller only when an instance and workflow are explicitly configured.
/// ```
/// let _ = vibe_wt::list::progressive_list;
/// ```
pub fn progressive_list(
    cwd: &Path,
    env: &WtEnv,
    args: &ListArgs,
    policy: DisplayPolicy,
    ci_source: Option<&dyn CiSource>,
) -> WtResult<serde_json::Value> {
    let max_age = match args.stale.as_deref() {
        None => u64::MAX,
        Some(s) => duration(s).ok_or_else(|| WtError::InvalidInput {
            field: "stale".into(),
            reason: "use a duration such as 30s, 15m, 1h or 7d".into(),
        })?,
    };
    let mut screen = render::Screen::new(policy.allows_prompt());
    let (mut rows, partial) = collect::collect(cwd, env, args, max_age, &mut screen, ci_source)?;
    let mut unknown = 0;
    rows.retain(|r| {
        if args.only_dirty && r.base.dirty.as_known().is_none()
            || args.only_merged && r.base.integration.is_absent()
        {
            unknown += 1;
        }
        (!args.only_dirty || r.base.dirty.as_known() == Some(&true))
            && (!args.only_merged || r.base.integration.as_known().is_some())
    });
    if let Some(sort) = args.sort {
        rows.sort_by(|a, b| {
            let c = match sort {
                ListSort::Branch => a.base.branch.cmp(&b.base.branch),
                ListSort::Recent => b.recent.cmp(&a.recent),
                ListSort::Size => b
                    .disk
                    .as_ref()
                    .filter(|d| !d.partial)
                    .map(|d| d.logical_bytes)
                    .cmp(
                        &a.disk
                            .as_ref()
                            .filter(|d| !d.partial)
                            .map(|d| d.logical_bytes),
                    ),
                ListSort::Dirty => {
                    Reverse(a.base.dirty.as_known()).cmp(&Reverse(b.base.dirty.as_known()))
                }
            };
            c.then_with(|| a.base.path.cmp(&b.base.path))
        });
    }
    if let Some(n) = args.limit {
        rows.truncate(n);
    }
    let mut v = serde_json::json!({"all_repos":args.all,"worktrees":rows});
    if partial {
        v["interrupted"] = true.into();
    }
    if unknown > 0 {
        v["unknown_filter_rows"] = unknown.into();
    }
    Ok(v)
}
fn duration(s: &str) -> Option<u64> {
    let end = s.bytes().take_while(u8::is_ascii_digit).count();
    let value = s[..end].parse::<u64>().ok()?;
    value.checked_mul(match &s[end..] {
        "" | "s" => 1,
        "m" => 60,
        "h" => 3600,
        "d" => 86400,
        _ => return None,
    })
}
