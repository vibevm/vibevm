//! The bounded text form of a units report (PROP-078 ##UNITS-TEXT-FORM):
//! the twin the CLI prints and the MCP tool returns as its text channel.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-TEXT-FORM");

use specmark::spec;

use super::UnitsReport;

/// Render the text form: a summary line, the observation line, and one
/// line per unit; the key, when present, is the last thing on its line.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-TEXT-FORM")]
pub fn render(report: &UnitsReport) -> String {
    let mut out = format!(
        "units 1: units={} truncated={}\n",
        report.units.len(),
        report.truncated
    );
    out.push_str(&format!(
        "observation_id={} source_digest={}\n",
        report.observation.observation_id, report.observation.source_digest
    ));
    for unit in &report.units {
        out.push_str(&format!(
            "{} kind={} space={}",
            unit.address, unit.kind, unit.space
        ));
        if let Some(key) = &unit.key {
            out.push_str(" key=");
            out.push_str(key);
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests;
