//! Locate the editable source of a phrase or position.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-COMMAND");

use crate::output;
use anyhow::Result;
use clap::Args;
use specmark::spec;
use std::{
    io::{self, Write},
    path::PathBuf,
};
use vibe_trace::providers::HostCodePositions;
use vibe_workspace::where_ctx::{DEFAULT_LIMIT, WhereReport};

#[derive(Debug, Args)]
pub struct WhereArgs {
    #[command(flatten)]
    pub target_pair: crate::cli::TargetPairArgs,
    /// Phrase to search for, or a one-based file:line position.
    query: String,
    /// Maximum number of hits to display (1 through 256).
    #[arg(long, default_value_t = DEFAULT_LIMIT, value_parser = clap::value_parser!(u16).range(1..=256))]
    limit: u16,
    /// Project to inspect.
    #[arg(long, default_value = ".")]
    path: PathBuf,
}

/// Print the shared report as one JSON document or as one line per hit after its count.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-COMMAND")]
pub fn run(ctx: &output::Context, args: WhereArgs) -> Result<()> {
    let selected = super::stealth_select::selected(&args.path, &args.target_pair)?;
    let report = WhereReport::inspect_anchored(
        &selected.selected_root,
        selected.bound_target.as_deref(),
        &args.query,
        args.limit,
        &HostCodePositions,
    )?;
    let mut out = io::stdout().lock();
    if ctx.is_json() {
        serde_json::to_writer(&mut out, &report)?;
        writeln!(out)?;
    } else {
        writeln!(out, "{}: {} match(es)", report.state, report.total_matching)?;
        for hit in report.hits {
            writeln!(
                out,
                "{}{}  {}  {}",
                hit.editable_source_path.as_deref().unwrap_or("?"),
                hit.authored_lines
                    .map(|(a, b)| format!(":{a}-{b}"))
                    .unwrap_or_default(),
                hit.spec_uri.as_deref().unwrap_or("?"),
                hit.snippet
            )?;
        }
    }
    Ok(())
}
