#![deny(unsafe_code)]
use crate::{
    WtError, WtResult,
    display::DisplayPolicy,
    git_client::blame::{BlameOptions, BlameTarget, blame},
};
use std::path::{Path, PathBuf};

#[derive(clap::Args, Debug, Clone)]
pub struct BlameArgs {
    #[arg(long, conflicts_with = "reverse")]
    pub rev: Option<String>,
    #[arg(long, value_name="N:M",value_parser=range)]
    pub lines: Option<(usize, usize)>,
    #[arg(short = 'w')]
    pub ignore_whitespace: bool,
    #[arg(short = 'M')]
    pub moves: bool,
    // Shadow the inherited short spelling only here: `vwt -C dir blame -C`.
    #[arg(long = "chdir")]
    pub chdir: Option<PathBuf>,
    #[arg(short = 'C')]
    pub copies: bool,
    #[arg(long = "ignore-rev", value_name = "OID")]
    pub ignore_revs: Vec<String>,
    #[arg(long, value_name = "BASE..TIP")]
    pub reverse: Option<String>,
    pub path: PathBuf,
}
fn range(s: &str) -> Result<(usize, usize), String> {
    s.split_once(':')
        .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))
        .filter(|&(a, b)| a > 0 && b >= a)
        .ok_or_else(|| "expected 1-based inclusive N:M".into())
}
pub(super) fn run(cwd: &Path, args: &BlameArgs, policy: DisplayPolicy) -> WtResult<()> {
    let bad = |reason: String| WtError::InvalidInput {
        field: "blame".into(),
        reason,
    };
    let target = if let Some(spec) = &args.reverse {
        let (base, tip) = spec
            .split_once("..")
            .filter(|(a, b)| !a.is_empty() && !b.is_empty() && !b.starts_with('.'))
            .ok_or_else(|| bad("expected BASE..TIP".into()))?;
        BlameTarget::ReverseRange {
            base: base.into(),
            tip: tip.into(),
        }
    } else {
        BlameTarget::Revision(args.rev.clone().unwrap_or_else(|| "HEAD".into()))
    };
    let options = BlameOptions {
        ignore_whitespace: args.ignore_whitespace,
        detect_moves: args.moves,
        detect_copies: args.copies,
        ignore_revs: args.ignore_revs.clone(),
        line_range: args.lines,
    };
    let report = blame(cwd, &args.path, &target, &options).map_err(bad)?;
    match policy {
        DisplayPolicy::Json => super::dispatch::print_json(&report),
        DisplayPolicy::Quiet => Ok(()),
        _ => {
            println!(
                "{} lines, {} commits at {}",
                report.lines.len(),
                report.commits.len(),
                report.rev_oid
            );
            Ok(())
        }
    }
}
