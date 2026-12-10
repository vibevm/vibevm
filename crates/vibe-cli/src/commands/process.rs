//! `vibe process status` (PROP-084 ##STATUS-COMMAND): a parser and a
//! printer over `vibe_requirements::process::process_status`.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-COMMAND");

use anyhow::Result;

use crate::cli::{ProcessArgs, ProcessSubcommand};
use crate::output::Context;

/// Print the status of one change's standard process; a refusal is an
/// error, so the command exits 1 and prints no report.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-COMMAND")]
pub fn run(ctx: &Context, args: ProcessArgs) -> Result<()> {
    match args.command {
        ProcessSubcommand::Status(status) => {
            let selected = super::stealth_select::selected(&status.path, &status.target_pair)?;
            let report = vibe_requirements::process::process_status_selected(
                &selected,
                &status.change,
                status.with_gates,
            )?;
            if ctx.is_json() {
                println!("{}", serde_json::to_string_pretty(&report)?);
                return Ok(());
            }
            let text = vibe_requirements::process::render_text(&report);
            if ctx.is_quiet() {
                ctx.summary(text.lines().next().unwrap_or_default());
            } else {
                print!("{text}");
            }
            Ok(())
        }
    }
}
