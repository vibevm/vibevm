#![deny(unsafe_code)]
//! `vibe change close`: record that a change is fully applied.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD");

use crate::{cli::ChangeCloseArgs, output::Context};
use vibe_requirements::change::{
    CloseOutcome, Named, close_change, close_dialect_change, read_dialect_changes, resolve,
};

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD")]
pub(super) fn run(ctx: &Context, args: ChangeCloseArgs) -> anyhow::Result<Option<u8>> {
    let selected = super::selected(&args.path, &args.target_pair)?;
    let read = read_dialect_changes(&selected)?;
    let (report, mount) = match resolve(&read, &args.id)? {
        Named::Native(id) if args.abandon.is_some() => (
            vibe_requirements::change::abandon_change(
                &selected,
                id,
                args.abandon.as_deref().unwrap_or_default(),
            )?,
            None,
        ),
        Named::Native(id) => (close_change(&selected, id)?, None),
        Named::Dialect(change) => {
            anyhow::ensure!(args.abandon.is_none(), "--abandon requires a native change");
            let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
            (
                close_dialect_change(&selected, &read, change, &today)?,
                Some(change.mount.as_str()),
            )
        }
    };
    if ctx.is_json() {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        let shown = super::dialect::shown_id(&report.change, mount);
        let outcome = match report.outcome {
            CloseOutcome::Abandoned => "abandoned",
            CloseOutcome::Closed => "closed",
            CloseOutcome::Refused => "refused",
        };
        println!("change {shown}: {outcome}");
        if let Some(path) = &report.path {
            println!("  wrote {path}");
        }
        for diagnostic in &report.diagnostics {
            if mount.is_some() {
                print!("{}", super::dialect::diagnostic_line(diagnostic));
            } else if report.outcome == CloseOutcome::Refused {
                println!(
                    "  {} {}",
                    diagnostic.code,
                    diagnostic.address.as_deref().unwrap_or("-")
                );
            }
        }
    }
    Ok((report.outcome == CloseOutcome::Refused).then_some(crate::exit_code::GENERAL))
}
