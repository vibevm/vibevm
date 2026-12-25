#![deny(unsafe_code)]
//! `vibe change fold`: fold a change into its documents.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND");

use crate::{cli::ChangeFoldArgs, output::Context};
use vibe_requirements::change::{
    FoldOutcome, FoldPlan, FoldResult, Named, OperationOutcome, apply_fold, plan_fold,
    read_change_model, read_documents,
};

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND")]
pub(super) fn run(ctx: &Context, args: ChangeFoldArgs) -> anyhow::Result<Option<u8>> {
    let selected = super::selected(&args.path, &args.target_pair)?;
    let read = vibe_requirements::change::read_dialect_changes(&selected)?;
    match vibe_requirements::change::resolve(&read, &args.id)? {
        Named::Native(id) => native(ctx, &args, &selected, id),
        Named::Dialect(change) => dialect(ctx, &args, &selected, &read, change),
    }
}

fn native(
    ctx: &Context,
    args: &ChangeFoldArgs,
    selected: &vibe_workspace::SelectedWorkspace,
    id: &str,
) -> anyhow::Result<Option<u8>> {
    let model = read_change_model(selected, id)?;
    let docs = read_documents(selected, &model)?;
    let evaluation = plan_fold(&model, &docs, args.allow_unpinned);
    if vibe_workflow::frontier::is_managed_import(id) {
        let project = vibe_safefs::Project::open(&selected.selected_root)?;
        vibe_workflow::frontier::verify_managed_apply(
            &project,
            id,
            &model,
            &docs,
            &evaluation,
            args.plan_only,
            args.allow_unpinned,
        )?;
    }
    if args.plan_only {
        let plan = &evaluation.plan;
        print_plan(ctx, &plan.change, plan)?;
        return Ok(plan.refused().then_some(crate::exit_code::GENERAL));
    }
    let result = apply_fold(selected, &model, &docs, evaluation)?;
    print_result(ctx, &result.change, &result)?;
    if !ctx.is_json() {
        for d in &result.diagnostics {
            if d.code == "unlanded-item" {
                print!("{}", super::dialect::diagnostic_line(d));
            }
        }
    }
    Ok((result.outcome != FoldOutcome::Applied).then_some(crate::exit_code::GENERAL))
}

/// `vibe change fold` for an open change of a dialect source (PROP-082 section 9).
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-CLOSURE-FOR-OPENSPEC"
)]
fn dialect(
    ctx: &crate::output::Context,
    args: &crate::cli::ChangeFoldArgs,
    selected: &vibe_workspace::SelectedWorkspace,
    read: &vibe_requirements::change::DialectChanges,
    change: &vibe_requirements::change::DialectChange,
) -> anyhow::Result<Option<u8>> {
    // PROP-082 ARCHIVE-MOVE: the date is read once, in UTC, and used by the plan and the move.
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let fold = vibe_requirements::change::plan_dialect_fold(read, change, args.allow_unpinned, &today)
        .ok_or_else(|| {
            anyhow::anyhow!(
                "violates REQ spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-CLOSURE-FOR-OPENSPEC: the change `{}` has no source row in this read ; fix: report this as a defect",
                change.id
            )
        })?;
    let shown = super::dialect::shown_id(&change.id, Some(&change.mount));
    if args.plan_only {
        print_plan(ctx, &shown, &fold.evaluation.plan)?;
        print_diagnostics(ctx, &fold.evaluation.plan.diagnostics);
        let refused = fold.stopped || fold.evaluation.plan.refused();
        return Ok(refused.then_some(crate::exit_code::GENERAL));
    }
    let result = vibe_requirements::change::apply_dialect_fold(selected, read, change, fold)?;
    print_result(ctx, &shown, &result)?;
    print_diagnostics(ctx, &result.diagnostics);
    Ok((result.outcome != FoldOutcome::Applied).then_some(crate::exit_code::GENERAL))
}

/// The diagnostics of a dialect fold, one line each, in the text form only.
fn print_diagnostics(ctx: &crate::output::Context, diagnostics: &[vibe_dialect::Diagnostic]) {
    if ctx.is_json() {
        return;
    }
    for diagnostic in diagnostics {
        print!("{}", super::dialect::diagnostic_line(diagnostic));
    }
}

fn print_result(ctx: &Context, shown: &str, result: &FoldResult) -> anyhow::Result<()> {
    if ctx.is_json() {
        println!("{}", serde_json::to_string_pretty(result)?);
        return Ok(());
    }
    let outcome = match result.outcome {
        FoldOutcome::Applied => "applied",
        FoldOutcome::Refused => "refused",
        FoldOutcome::Restored => "restored",
    };
    println!("change {shown}: {outcome}");
    for op in &result.operations {
        print!("  {} ", op.id);
        print_operation_outcome(op.outcome, op.code);
    }
    for path in &result.files {
        println!("  wrote {path}");
    }
    Ok(())
}

fn print_operation_outcome(outcome: OperationOutcome, code: Option<&str>) {
    let word = match outcome {
        OperationOutcome::Apply => "apply",
        OperationOutcome::Applied => "applied",
        OperationOutcome::AlreadyApplied => "already-applied",
        OperationOutcome::Refused => "refused",
    };
    match code {
        Some(code) => println!("{word} {code}"),
        None => println!("{word}"),
    }
}

fn print_plan(ctx: &Context, shown: &str, plan: &FoldPlan) -> anyhow::Result<()> {
    if ctx.is_json() {
        let mut preview = serde_json::to_value(plan)?;
        preview["landing_map"] = serde_json::to_value(&plan.landing_map)?;
        println!("{}", serde_json::to_string_pretty(&preview)?);
        return Ok(());
    }
    println!(
        "change {}: freshness {}, {} operation(s)",
        shown,
        plan.freshness.as_str(),
        plan.operations.len()
    );
    for op in &plan.operations {
        print!("  {} {} {} ", op.id, op.class, op.target);
        print_operation_outcome(op.outcome, op.code);
    }
    for entry in &plan.landing_map {
        if let Some(address) = &entry.address {
            println!("  landing {} -> {address}", entry.item);
        } else if entry.operation.is_none()
            || plan
                .diagnostics
                .iter()
                .any(|d| d.code == "unlanded-item" && d.address.as_ref() == Some(&entry.item))
        {
            println!("  unlanded-item: {}", entry.item);
        }
    }
    for drop in &plan.would_drop {
        println!(
            "  would drop {} from {}",
            drop.missing.join(", "),
            drop.target
        );
    }
    Ok(())
}
