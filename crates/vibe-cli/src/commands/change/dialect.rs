//! Text forms of dialect changes in `vibe change list|show|check` (PROP-081
//! ##HOST-QUERIES-READ-SOURCES): a dialect change is shown as `<mount>:<name>`,
//! and each diagnostic of the lowering takes one line.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#HOST-QUERIES-READ-SOURCES");

use vibe_requirements::change::DialectChangeReport;

/// The name a change is shown under: `<mount>:<id>` for a dialect change.
pub(super) fn shown_id(id: &str, mount: Option<&str>) -> String {
    match mount {
        Some(mount) => format!("{mount}:{id}"),
        None => id.to_string(),
    }
}

/// One diagnostic as an indented line: severity, code, location, message.
pub(super) fn diagnostic_line(diagnostic: &vibe_dialect::Diagnostic) -> String {
    let location = match (&diagnostic.file, diagnostic.start_line, diagnostic.end_line) {
        (Some(file), Some(start), Some(end)) => format!("{file}:{start}-{end}"),
        (Some(file), _, _) => file.clone(),
        (None, _, _) => "-".to_string(),
    };
    format!(
        "  {} {} {location} {}\n",
        diagnostic.severity.as_str(),
        diagnostic.code,
        diagnostic.message
    )
}

/// The text form of `vibe change show` for a dialect change.
pub(super) fn show_text(report: &DialectChangeReport) -> String {
    let mut text = format!(
        "change {}:{}: {}/{}\n  directory: {}\n",
        report.mount, report.id, report.dialect, report.edition, report.directory
    );
    for operation in &report.operations {
        text.push_str(&format!(
            "  op {} {} {} {}\n",
            operation.id,
            operation.class,
            operation.target,
            operation.base.as_deref().unwrap_or("unpinned")
        ));
    }
    for diagnostic in &report.diagnostics {
        text.push_str(&diagnostic_line(diagnostic));
    }
    text
}
