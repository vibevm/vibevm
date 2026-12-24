#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-COMMANDS");

mod answer;
mod apply;
mod ask;
mod close;
mod dialect;
mod home;
mod new;
mod op;
mod pin;
mod questions;
mod rebase;
mod review;

use super::stealth_select::selected;
use crate::cli::{ChangeArgs, ChangeCheckArgs, ChangeListArgs, ChangeShowArgs, ChangeSubcommand};
use crate::output::Context;
use anyhow::{Context as _, Result};
use std::fmt::Write as _;
use vibe_requirements::change::{
    CaptureStatus, ChangeCheck, ChangeList, ChangeReport, ShownChange, check_changes, list_changes,
    show_change,
};

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-COMMANDS")]
pub(crate) fn run(ctx: &Context, args: ChangeArgs) -> Result<Option<u8>> {
    match args.command {
        ChangeSubcommand::List(args) => list(ctx, args).map(|()| None),
        ChangeSubcommand::Show(args) => show(ctx, args).map(|()| None),
        ChangeSubcommand::Check(args) => check(ctx, args),
        ChangeSubcommand::Review(args) => review::run(ctx, args),
        ChangeSubcommand::New(args) => new::run(ctx, args).map(|()| None),
        ChangeSubcommand::Op(args) => op::run(ctx, args),
        ChangeSubcommand::Pin(args) => pin::run(ctx, args),
        ChangeSubcommand::Fold(args) => apply::run(ctx, args),
        ChangeSubcommand::Close(args) => close::run(ctx, args),
        ChangeSubcommand::Rebase(args) => rebase::run(ctx, args).map(|()| None),
        ChangeSubcommand::Ask(args) => ask::run(ctx, args).map(|()| None),
        ChangeSubcommand::Answer(args) => answer::run(ctx, args).map(|()| None),
        ChangeSubcommand::Questions(args) => questions::run(ctx, args).map(|()| None),
    }
}

fn list(ctx: &Context, args: ChangeListArgs) -> Result<()> {
    emit(
        ctx,
        &list_changes(&selected(&args.path, &args.target_pair)?)?,
        list_text,
    )
}

fn show(ctx: &Context, args: ChangeShowArgs) -> Result<()> {
    emit(
        ctx,
        &show_change(&selected(&args.path, &args.target_pair)?, &args.id)?,
        |shown| match shown {
            ShownChange::Native(report) => show_text(report),
            ShownChange::Dialect(report) => Ok(dialect::show_text(report)),
        },
    )
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-CHECK")]
fn check(ctx: &Context, args: ChangeCheckArgs) -> Result<Option<u8>> {
    let selected = selected(&args.path, &args.target_pair)?;
    let doc = if args.merge_gate {
        vibe_requirements::change::merge_gate(
            &selected,
            &chrono::Utc::now().date_naive().to_string(),
        )?
    } else if let Some(reference) = args.against {
        let id = args.id.context("--against requires one native change id")?;
        let today = chrono::Utc::now().date_naive().to_string();
        vibe_requirements::change::replay::check_against(&selected, &id, &reference, &today)?
    } else {
        let ids = args.id.into_iter().chain(args.ids).collect::<Vec<_>>();
        check_changes(&selected, &ids)?
    };
    emit(ctx, &doc, check_text)?;
    Ok((!doc.passed).then_some(crate::exit_code::GENERAL))
}

fn emit<T: serde::Serialize>(
    ctx: &Context,
    doc: &T,
    render: fn(&T) -> Result<String>,
) -> Result<()> {
    if ctx.is_json() {
        println!("{}", serde_json::to_string_pretty(doc)?);
    } else {
        let text = render(doc)?;
        if ctx.is_quiet() {
            ctx.summary(text.lines().last().unwrap_or_default());
        } else {
            print!("{text}");
        }
    }
    Ok(())
}

fn list_text(list: &ChangeList) -> Result<String> {
    if list.changes.is_empty() {
        return Ok("no authored changes\n".into());
    }
    let mut text = String::new();
    for row in &list.changes {
        if let Some(mount) = row.mount.as_deref() {
            let id = dialect::shown_id(&row.id, Some(mount));
            let suffix = if row.valid { "" } else { " (invalid)" };
            if row.lifecycle != "unknown" {
                write!(text, "[{}] ", row.lifecycle)?;
            }
            writeln!(text, "{id}{suffix}")?;
            continue;
        }
        writeln!(
            text,
            "[{}] {} {}",
            row.lifecycle,
            row.id,
            row.title.as_deref().unwrap_or("(invalid)")
        )?;
    }
    Ok(text)
}

fn show_text(doc: &ChangeReport) -> Result<String> {
    let mut text = format!(
        "change {}: {}\n  slug: {}\n  node: {}\n  intent: {}\n  work: {}\n",
        doc.id, doc.title, doc.slug, doc.selected_node, doc.intent_digest, doc.work_digest
    );
    for d in &doc.documents {
        let presence = if d.present { "present" } else { "absent" };
        writeln!(text, "  document {} {} {presence}", d.role, d.path)?;
    }
    for item in &doc.work {
        let after = item.predecessors.join(",");
        let needs = item
            .needs
            .iter()
            .map(|n| format!("{}:{}", n.kind, n.target))
            .collect::<Vec<_>>()
            .join(",");
        writeln!(
            text,
            "  item {} after {} needs {}",
            item.id,
            if after.is_empty() { "-" } else { &after },
            if needs.is_empty() { "-" } else { &needs }
        )?;
    }
    for origin in &doc.origins {
        writeln!(
            text,
            "  origin {} locked {} manifest {}",
            origin.package,
            origin.locked_version.as_deref().unwrap_or("-"),
            status_word(origin.manifest.status)
        )?;
        for citation in &origin.documents {
            writeln!(
                text,
                "    {} {}",
                citation.address,
                status_word(citation.status)
            )?;
        }
    }
    Ok(text)
}

fn status_word(s: CaptureStatus) -> &'static str {
    match s {
        CaptureStatus::Matched => "matched",
        CaptureStatus::Stale => "stale",
        CaptureStatus::Missing => "missing",
        CaptureStatus::Unavailable => "unavailable",
    }
}

fn check_text(check: &ChangeCheck) -> Result<String> {
    let mut text = String::new();
    let mut passed = 0;
    for row in &check.changes {
        passed += usize::from(row.passed);
        writeln!(
            text,
            "{} {}",
            dialect::shown_id(&row.id, row.mount.as_deref()),
            if row.passed { "passed" } else { "failed" }
        )?;
        if let (Some(reference), Some(oid)) = (&row.target_ref, &row.target_oid) {
            writeln!(text, "  target_ref={reference} target_oid={oid}")?;
        }
        for problem in &row.problems {
            writeln!(text, "  {problem}")?;
        }
        for op in &row.operations {
            let marker = if op.already_applied {
                " already-applied"
            } else {
                ""
            };
            writeln!(
                text,
                "  op {} {} {} {}{marker}",
                op.id,
                op.class,
                op.target,
                op.freshness.as_str()
            )?;
        }
        for diagnostic in &row.diagnostics {
            text.push_str(&dialect::diagnostic_line(diagnostic));
        }
    }
    writeln!(
        text,
        "{passed} passed, {} failed",
        check.changes.len() - passed
    )?;
    Ok(text)
}
