//! `vibe change pin`: write the current state into the pins of a delta.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND");

use vibe_requirements::change::HeldChange;

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND")]
pub(super) fn run(
    ctx: &crate::output::Context,
    args: crate::cli::ChangePinArgs,
) -> anyhow::Result<Option<u8>> {
    use vibe_requirements::change::{Named, plan_dialect_pins, read_dialect_changes, resolve};

    let selected = super::selected(&args.path, &args.target_pair)?;
    let read = read_dialect_changes(&selected)?;
    let id = match resolve(&read, &args.id)? {
        Named::Native(id) => id,
        Named::Dialect(change) => {
            anyhow::ensure!(
                change.dialect == "openspec",
                "violates REQ spec://org.vibevm.core/vibevm/common/PROP-082#PIN-COMMAND-FOR-OPENSPEC: dialect `{}` does not use OpenSpec pins ; fix: name an OpenSpec or native change",
                change.dialect
            );
            let pins = plan_dialect_pins(&read, change, args.refresh).ok_or_else(|| anyhow::anyhow!("violates REQ spec://org.vibevm.core/vibevm/common/PROP-082#PIN-COMMAND-FOR-OPENSPEC: no recipe reads the change `{}` ; fix: report this as a defect", change.id))?;
            let mut written = 0;
            if let Some(text) = &pins.text {
                vibe_safefs::Project::open(&pins.source_root)?
                    .write_atomic(&pins.path, text.as_bytes())
                    .map_err(vibe_safefs::PublishError::into_report)?;
                written = pins
                    .report
                    .operations
                    .iter()
                    .filter(|row| row.after.is_some() && row.after != row.before)
                    .count();
            }
            if ctx.is_json() {
                println!("{}", serde_json::to_string_pretty(&pins.report)?);
            } else {
                let shown = super::dialect::shown_id(&change.id, Some(&change.mount));
                println!("change {shown}: {written} pin(s) written");
                for row in &pins.report.operations {
                    println!(
                        "  {} {} -> {}",
                        row.id,
                        row.before.as_deref().unwrap_or("-"),
                        row.after.as_deref().unwrap_or("-")
                    );
                }
                for diagnostic in &pins.report.diagnostics {
                    print!("{}", super::dialect::diagnostic_line(diagnostic));
                }
            }
            return Ok(pins.refused.then_some(crate::exit_code::GENERAL));
        }
    };
    let report = HeldChange::pin(&selected, id, args.refresh).map_err(anyhow::Error::from_boxed)?;
    let written = report
        .operations
        .iter()
        .filter(|row| row.after != row.before)
        .count();
    let refused = report
        .diagnostics
        .iter()
        .any(|d| d.severity == vibe_dialect::Severity::Error);
    if ctx.is_json() {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!("change {}: {written} pin(s) written", report.change);
        for row in &report.operations {
            println!(
                "  {} {} -> {}",
                row.id,
                row.before.as_deref().unwrap_or("-"),
                row.after.as_deref().unwrap_or("-")
            );
        }
        for diagnostic in &report.diagnostics {
            if diagnostic.severity == vibe_dialect::Severity::Error {
                print!("{}", super::dialect::diagnostic_line(diagnostic));
                if let Some(fix) = &diagnostic.fix {
                    println!("  fix: {fix}");
                }
                continue;
            }
            println!(
                "  warning {} {}",
                diagnostic.code,
                diagnostic.address.as_deref().unwrap_or("-")
            );
        }
    }
    Ok(refused.then_some(crate::exit_code::GENERAL))
}
