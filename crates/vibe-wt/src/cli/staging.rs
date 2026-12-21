#![deny(unsafe_code)]
use crate::{
    RepoContext, WtError, WtResult,
    display::{DisplayPolicy, safe_text},
    git_client::*,
};
use std::{collections::BTreeMap, path::Path};
#[derive(Debug, Clone, clap::Args)]
pub struct StageArgs {
    #[arg(long)]
    pub dry_run: bool,
    pub paths: Vec<String>,
    #[arg(long, value_delimiter = ',')]
    pub hunks: Vec<String>,
    #[arg(long, value_delimiter = ',')]
    pub lines: Vec<String>,
}
fn bad(reason: &str) -> WtError {
    WtError::InvalidInput {
        field: "selection".into(),
        reason: reason.into(),
    }
}
pub(super) fn positive(n: &str) -> WtResult<usize> {
    n.parse()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| bad("expected a one-based positive number (1 or greater)"))
}
pub(super) fn run(cwd: &Path, args: StageArgs, reverse: bool, p: DisplayPolicy) -> WtResult<()> {
    let repo = crate::git::audit::without_preview_writes(|| RepoContext::discover(cwd))?;
    let root = repo
        .worktree_root
        .as_deref()
        .ok_or_else(|| bad("working tree required"))?;
    let mut selections = BTreeMap::<String, StageSelection>::new();
    for path in args.paths {
        selections.entry(path.clone()).or_default().path = path.clone();
    }
    for (lines, specs) in [(false, args.hunks), (true, args.lines)] {
        for spec in specs {
            let (path, range) = spec
                .rsplit_once(':')
                .ok_or_else(|| bad("expected path:number or path:start-end"))?;
            let entry = selections.entry(path.into()).or_default();
            entry.path = path.into();
            if lines {
                let (a, b) = range.split_once('-').unwrap_or((range, range));
                let (start, end) = (positive(a)?, positive(b)?);
                if start > end {
                    return Err(bad("line range start exceeds end"));
                }
                entry.lines.push(LineRange { start, end });
            } else {
                entry.hunks.push(positive(range)?);
            }
        }
    }
    let picks = selections.into_values().collect::<Vec<_>>();
    if picks.is_empty() {
        return Err(bad("provide paths, --hunks or --lines"));
    }
    if args.dry_run {
        let selections = preview_stage_selection(root, &picks, reverse)?;
        let paths = selections.iter().map(|s| &s.path).collect::<Vec<_>>();
        if p == DisplayPolicy::Json {
            let keys = selections
                .iter()
                .flat_map(|s| &s.hunk_keys)
                .collect::<Vec<_>>();
            println!(
                "{}",
                serde_json::json!({"dry_run":true,"paths":paths,"would_stage":!reverse,"would_unstage":reverse,"selections":selections,"hunk_keys":keys})
            );
        } else if p != DisplayPolicy::Quiet {
            for path in paths {
                println!(
                    "Would {} {}",
                    if reverse { "unstage" } else { "stage" },
                    safe_text(path)
                );
            }
        }
        return Ok(());
    }
    let paths = if reverse {
        unstage_selection(root, &picks)?
    } else {
        stage_selection(root, &picks)?
    };
    live::reconcile_after_write(&repo, root)?;
    if p == DisplayPolicy::Json {
        println!("{}", serde_json::json!({"paths":paths,"staged":!reverse}));
    } else if p != DisplayPolicy::Quiet {
        for path in paths {
            println!(
                "{} {}",
                if reverse { "Unstaged" } else { "Staged" },
                safe_text(&path)
            );
        }
    }
    Ok(())
}
