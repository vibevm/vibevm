//! `vibe change close`: record that a change is fully applied.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD");

use crate::{cli::ChangeCloseArgs, output::Context};
use vibe_requirements::change::{CloseOutcome, close_change};

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD")]
pub(super) fn run(ctx: &Context, args: ChangeCloseArgs) -> anyhow::Result<Option<u8>> {
    let selected = super::selected(&args.path)?;
    let report = close_change(&selected, &args.id)?;
    if ctx.is_json() {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        match report.outcome {
            CloseOutcome::Closed => {
                println!("change {}: closed", report.change);
                if let Some(path) = &report.path {
                    println!("  wrote {path}");
                }
            }
            CloseOutcome::Refused => {
                println!("change {}: refused", report.change);
                for diagnostic in &report.diagnostics {
                    println!(
                        "  {} {}",
                        diagnostic.code,
                        diagnostic.address.as_deref().unwrap_or("-")
                    );
                }
            }
        }
    }
    Ok((report.outcome == CloseOutcome::Refused).then_some(crate::exit_code::GENERAL))
}
