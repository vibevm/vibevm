specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-TEXT-FORM");

use super::ChangeReviewReport;
use crate::change::{OperationOutcome, WritablePreview};
use crate::coverage::snapshot_line;

fn outcome(word: OperationOutcome) -> &'static str {
    match word {
        OperationOutcome::Apply => "apply",
        OperationOutcome::Applied => "applied",
        OperationOutcome::AlreadyApplied => "already-applied",
        OperationOutcome::Refused => "refused",
    }
}

fn preview(word: WritablePreview) -> &'static str {
    match word {
        WritablePreview::CheckedOk => "checked-ok",
        WritablePreview::CheckedRefused => "checked-refused",
        WritablePreview::UncheckedRefusedPlan => "unchecked-refused-plan",
    }
}

// Keep authored metadata on one line. Diff bytes do not pass through here.
fn single_line(text: &str) -> String {
    text.replace("\r\n", " ").replace(['\r', '\n'], " ")
}

fn inline(text: &str) -> String {
    let mut out = String::new();
    let text = single_line(text);
    let mut chars = text.chars().peekable();
    let mut previous = None::<char>;
    while let Some(c) = chars.next() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '\\' | '`' | '*' | '[' | ']' | '|' | '~' | '$' => {
                out.push('\\');
                out.push(c);
            }
            // Intraword underscores and URI fragments are already literal.
            '_' if !(previous.is_some_and(char::is_alphanumeric)
                && chars.peek().is_some_and(|c| c.is_alphanumeric())) =>
            {
                out.push_str("\\_")
            }
            '#' if previous.is_none_or(char::is_whitespace) => out.push_str("\\#"),
            _ => out.push(c),
        }
        previous = Some(c);
    }
    out
}

fn fence(out: &mut String, diff: &str, info: &str) {
    let longest = diff.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let ticks = "`".repeat(3.max(longest + 1));
    out.push_str(&ticks);
    out.push_str(info);
    out.push('\n');
    out.push_str(diff);
    if !diff.is_empty() && !diff.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(&ticks);
    out.push('\n');
}

/// Render a held change review as line-oriented text, including empty proposed diffs.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-TEXT-FORM")]
pub fn render_text(report: &ChangeReviewReport) -> String {
    let mut out = format!(
        "change-review: change={} target={} freshness={} writable_preview={} operations={}\n",
        single_line(&report.change),
        single_line(&report.target_ref),
        report.aggregate_freshness.as_str(),
        preview(report.writable_preview),
        report.operations.len(),
    );
    for op in &report.operations {
        out.push_str(&format!(
            "{} {} {} outcome={} code={} diff={}\n",
            op.id,
            op.class,
            op.target,
            outcome(op.outcome),
            op.code.as_deref().unwrap_or("-"),
            op.diff_mode
        ));
        if let Some(diff) = &op.unified_diff {
            fence(&mut out, diff, "");
        }
        if op.pinned_base_status.as_deref() == Some("unavailable") {
            out.push_str("base text unavailable\n");
        }
    }
    append_sections(&mut out, report, false);
    out
}

/// Render the same held review as a pull-request document, leaving diff content literal.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-MARKDOWN-FORM")]
pub fn render_markdown(report: &ChangeReviewReport) -> String {
    let mut out = format!(
        "# Change review — {}\n\nTarget: {}\n",
        inline(&report.change),
        inline(&report.target_ref)
    );
    if let Some(oid) = &report.target_oid {
        out.push_str(&format!("\nCommit: {}\n", inline(oid)));
    }
    out.push_str(&format!(
        "\nFreshness: {}\n\nWritable preview: {}\n",
        report.aggregate_freshness.as_str(),
        preview(report.writable_preview)
    ));
    for op in &report.operations {
        out.push_str(&format!(
            "\n## {} {} {}\n\nOutcome: {}\n",
            inline(&op.id),
            inline(op.class),
            inline(&op.target),
            outcome(op.outcome)
        ));
        if let Some(code) = &op.code {
            out.push_str(&format!("\nCode: {}\n", inline(code)));
        }
        if op.class == "move" {
            out.push_str(&format!(
                "\nOld parent: {}\n\nDestination parent: {}\n",
                inline(op.old_parent.as_deref().unwrap_or("-")),
                inline(op.parent.as_deref().unwrap_or("-"))
            ));
        } else if op.class == "rename"
            && let Some(key) = &op.rename_target
        {
            out.push_str(&format!("\nDestination key: {}\n", inline(key)));
        }
        if op.pinned_base_status.as_deref() == Some("unavailable") {
            out.push_str("\nbase text unavailable\n");
        }
        if let Some(diff) = op.unified_diff.as_deref().filter(|d| !d.is_empty()) {
            out.push('\n');
            fence(&mut out, diff, "diff");
        }
    }
    append_sections(&mut out, report, true);
    out
}

fn append_sections(out: &mut String, report: &ChangeReviewReport, markdown: bool) {
    let mut section = |heading: &str, rows: &mut dyn Iterator<Item = String>| {
        if markdown {
            out.push_str(&format!("\n## {heading}\n\n"));
        }
        for row in rows {
            if markdown {
                out.push_str("- ");
                out.push_str(&inline(&row));
            } else {
                out.push_str(&single_line(&row));
            }
            out.push('\n');
        }
    };
    if !report.would_drop.is_empty() {
        section(
            "Would drop",
            &mut report.would_drop.iter().map(|d| {
                format!(
                    "would drop {}: {} missing={}",
                    d.operation,
                    d.target,
                    d.missing.join(",")
                )
            }),
        );
    }
    if !report.open_questions.is_empty() {
        section(
            "Open questions",
            &mut report
                .open_questions
                .iter()
                .map(|q| format!("question {} state={}: {}", q.id, q.state, q.text)),
        );
    }
    if let Some(rows) = &report.coverage {
        let snapshot = report.coverage_snapshot.as_ref().map(snapshot_line);
        section(
            "Coverage",
            &mut snapshot.into_iter().chain(
                rows.iter()
                    .map(|r| format!("{} state={}", r.address, r.coverage_state)),
            ),
        );
    }
}
