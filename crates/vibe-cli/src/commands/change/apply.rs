//! `vibe change apply`: fold a change into its documents.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND");

use crate::{cli::ChangeApplyArgs, output::Context};
use vibe_requirements::change::{
    FoldPlan, OperationOutcome, plan_fold, read_change_model, read_documents,
};

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND")]
pub(super) fn run(ctx: &Context, args: ChangeApplyArgs) -> anyhow::Result<Option<u8>> {
    let selected = super::selected(&args.path)?;
    let model = read_change_model(&selected, &args.id)?;
    let docs = read_documents(&selected, &model)?;
    let evaluation = plan_fold(&model, &docs, args.allow_unpinned);
    if ctx.is_json() {
        println!("{}", serde_json::to_string_pretty(&evaluation.plan)?);
    } else {
        print_text(&evaluation.plan);
    }
    Ok(evaluation
        .plan
        .refused()
        .then_some(crate::exit_code::GENERAL))
}

fn print_text(plan: &FoldPlan) {
    println!(
        "change {}: freshness {}, {} operation(s)",
        plan.change,
        plan.freshness.as_str(),
        plan.operations.len()
    );
    for op in &plan.operations {
        let outcome = match op.outcome {
            OperationOutcome::Apply => "apply",
            OperationOutcome::Applied => "applied",
            OperationOutcome::AlreadyApplied => "already-applied",
            OperationOutcome::Refused => "refused",
        };
        print!("  {} {} {} {}", op.id, op.class, op.target, outcome);
        if let Some(code) = op.code {
            print!(" {code}");
        }
        println!();
    }
    for drop in &plan.would_drop {
        println!(
            "  would drop {} from {}",
            drop.missing.join(", "),
            drop.target
        );
    }
}
