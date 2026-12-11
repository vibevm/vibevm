specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-COMMAND");

use crate::{cli::CoverageArgs, output::Context};
use anyhow::{Context as _, Result};
use vibe_requirements::coverage::{CoverageQuery, coverage_query, parse_evidence, render_text};
use vibe_trace::providers::HostTraceCoverage;

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-COMMAND")]
pub fn run(ctx: &Context, args: CoverageArgs) -> Result<()> {
    let query = CoverageQuery {
        change: args.change,
        prefix: args.prefix,
    };
    let selected = super::stealth_select::selected(&args.path, &args.target_pair)
        .with_context(|| format!("resolving the selected node at `{}`", args.path.display()))?;
    let format = super::reinstall::effective_rederive_format(&selected.workspace.root_manifest)?;
    let evidence = match args.evidence {
        None => Vec::new(),
        Some(path) => {
            let bytes = std::fs::read(&path)
                .with_context(|| format!("reading coverage evidence at `{}`", path.display()))?;
            parse_evidence(&bytes)?
        }
    };
    let today = chrono::Utc::now().date_naive().to_string();
    let report = coverage_query(
        &selected,
        &query,
        format,
        &evidence,
        &today,
        &HostTraceCoverage::with_target(
            selected.selected_root.clone(),
            selected.bound_target.clone(),
        ),
    )?;
    if ctx.is_json() {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!("{}", render_text(&report));
    }
    Ok(())
}
