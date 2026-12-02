//! `vibe change apply`: fold a change into its documents.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND");

use crate::{cli::ChangeApplyArgs, output::Context};
use vibe_requirements::change::{
    FoldOutcome, FoldPlan, FoldResult, OperationOutcome, apply_fold, plan_fold, read_change_model,
    read_documents,
};

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND")]
pub(super) fn run(ctx: &Context, args: ChangeApplyArgs) -> anyhow::Result<Option<u8>> {
    let selected = super::selected(&args.path)?;
    let model = read_change_model(&selected, &args.id)?;
    let docs = read_documents(&selected, &model)?;
    let evaluation = plan_fold(&model, &docs, args.allow_unpinned);
    if args.plan_only {
        if ctx.is_json() {
            println!("{}", serde_json::to_string_pretty(&evaluation.plan)?);
        } else {
            print_text(&evaluation.plan);
        }
        return Ok(evaluation
            .plan
            .refused()
            .then_some(crate::exit_code::GENERAL));
    }
    let result = apply_fold(&selected, &model, &docs, evaluation)?;
    if ctx.is_json() {
        println!("{}", serde_json::to_string_pretty(&result)?);
    } else {
        print_result(&result);
    }
    Ok((result.outcome != FoldOutcome::Applied).then_some(crate::exit_code::GENERAL))
}

fn print_result(result: &FoldResult) {
    let outcome = match result.outcome {
        FoldOutcome::Applied => "applied",
        FoldOutcome::Refused => "refused",
        FoldOutcome::Restored => "restored",
    };
    println!("change {}: {outcome}", result.change);
    for op in &result.operations {
        print!("  {} ", op.id);
        print_operation_outcome(op.outcome, op.code);
    }
    for path in &result.files {
        println!("  wrote {path}");
    }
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

fn print_text(plan: &FoldPlan) {
    println!(
        "change {}: freshness {}, {} operation(s)",
        plan.change,
        plan.freshness.as_str(),
        plan.operations.len()
    );
    for op in &plan.operations {
        print!("  {} {} {} ", op.id, op.class, op.target);
        print_operation_outcome(op.outcome, op.code);
    }
    for drop in &plan.would_drop {
        println!(
            "  would drop {} from {}",
            drop.missing.join(", "),
            drop.target
        );
    }
}
