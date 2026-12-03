specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-PAYLOAD-AND-OPID");

use crate::{
    cli::{ChangeOpArgs, ChangeOpVerb},
    output::Context,
};
use vibe_requirements::change::{
    BasePin, Operation, OperationClass,
    op::{ChangeOpReport, append},
};

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-REPORT")]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-REMOVE")]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-RENAME")]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-MOVE")]
pub(super) fn run(ctx: &Context, args: ChangeOpArgs) -> anyhow::Result<Option<u8>> {
    use OperationClass::{Move, Remove, Rename};
    let (common, class, reason, heir, to_key, parent) = match args.verb {
        ChangeOpVerb::Remove {
            common,
            reason,
            heir,
        } => (common, Remove, reason, heir, None, None),
        ChangeOpVerb::Rename { common, to_key } => (common, Rename, None, None, Some(to_key), None),
        ChangeOpVerb::Move { common, parent } => (common, Move, None, None, None, Some(parent)),
    };
    let op = Operation {
        id: String::new(),
        class,
        target: common.target,
        reason,
        heir,
        to_key,
        parent,
        base: BasePin::Unpinned,
        payload: None,
    };
    let report = match super::selected(&common.path) {
        Ok(selected) => append(&selected, &common.change, common.op_id.as_deref(), op),
        Err(error) => ChangeOpReport::unavailable(&common.change, format!("{error:#}")),
    };
    if ctx.is_json() {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        if let Some(op) = &report.operation {
            println!("{}", op.id);
        }
        for d in &report.diagnostics {
            eprint!("{}", super::dialect::diagnostic_line(d));
            if let Some(fix) = &d.fix {
                eprintln!("  fix: {fix}");
            }
        }
    }
    Ok(report
        .diagnostics
        .iter()
        .any(|d| d.severity == vibe_dialect::Severity::Error)
        .then_some(crate::exit_code::GENERAL))
}
