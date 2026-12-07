//! `vibe units` — the read-only units surface (PROP-078 ##UNITS-QUERY-SURFACES,
//! ##UNITS-TEXT-FORM): a parser and a renderer over vibe_requirements::units::units_query.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-QUERY-SURFACES");

use crate::{cli::UnitsArgs, output::Context};
use anyhow::{Context as _, Result};
use specmark::spec;
use vibe_requirements::units::{UnitsContext, UnitsQuery, text, units_query};

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-QUERY-SURFACES")]
pub fn run(ctx: &Context, args: UnitsArgs) -> Result<()> {
    let query = UnitsQuery::try_new(
        args.address_prefix.as_deref(),
        args.kind.as_deref(),
        args.space.as_deref(),
        args.key.as_deref(),
        args.limit,
    )?;
    let selected = vibe_workspace::Workspace::discover_selected(&args.path)
        .with_context(|| format!("resolving the selected node at `{}`", args.path.display()))?;
    let context = UnitsContext {
        selected_root: selected.selected_root,
        observed_at: chrono::Utc::now(),
        materialized_format: Some(super::reinstall::effective_rederive_format(
            &selected.workspace.root_manifest,
        )?),
    };
    let report = units_query(&query, &context)?;
    if ctx.is_json() {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        for d in &report.diagnostics {
            let file = d.file.as_deref().unwrap_or("source");
            let line = d.start_line.map(|n| format!(":{n}")).unwrap_or_default();
            eprintln!(
                "{file}{line}: {}: {}; fix: {}",
                d.code,
                d.message,
                d.fix
                    .as_deref()
                    .unwrap_or("check source availability and rerun vibe units")
            );
        }
        let text = text::render(&report);
        if ctx.is_quiet() {
            ctx.summary(text.lines().next().unwrap_or_default());
        } else {
            print!("{text}");
        }
    }
    Ok(())
}
