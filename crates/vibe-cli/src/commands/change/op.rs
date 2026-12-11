specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-PAYLOAD-AND-OPID");

use crate::{
    cli::{BodyArgs, ChangeOpArgs, ChangeOpVerb, UnitArgs},
    output::Context,
};
use vibe_requirements::change::{
    BasePin, Operation, OperationClass,
    op::{BodyInput, ChangeOpReport, PayloadInput, UnitFields, append},
};

fn body(b: BodyArgs) -> Option<BodyInput> {
    b.body
        .map(BodyInput::Text)
        .or_else(|| b.body_file.map(BodyInput::File))
}
fn fields(f: UnitArgs) -> UnitFields {
    UnitFields {
        kind: f.kind,
        key: f.key,
        labels: f.label,
        body: body(f.body),
    }
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-COMMAND")]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-REPORT")]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-REMOVE")]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-RENAME")]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-MOVE")]
pub(super) fn run(ctx: &Context, args: ChangeOpArgs) -> anyhow::Result<Option<u8>> {
    use OperationClass::*;
    let mut payload = None;
    let (common, class, reason, heir, to_key, parent) = match args.verb {
        ChangeOpVerb::Drop {
            op_id,
            change,
            path,
            target_pair,
        } => {
            let report = match super::selected(&path, &target_pair) {
                Ok(sel) => vibe_requirements::change::op::drop_pending(&sel, &change, &op_id),
                Err(e) => ChangeOpReport::unavailable(&change, e),
            };
            return render(ctx, report);
        }
        ChangeOpVerb::AddDoc { common, title } => {
            payload = Some(PayloadInput::Document(title));
            (common, AddDoc, None, None, None, None)
        }
        ChangeOpVerb::Add {
            common,
            parent,
            title,
            fields: f,
            relates,
            payload_file,
        } => {
            payload = Some(match payload_file {
                Some(path) => PayloadInput::AddFile(path),
                None => PayloadInput::Add {
                    title: title
                        .ok_or_else(|| anyhow::anyhow!("add requires --title or --payload-file"))?,
                    fields: fields(f),
                    relates,
                },
            });
            (common, Add, None, None, None, Some(parent))
        }
        ChangeOpVerb::Retext { common, body: b } => {
            payload = Some(PayloadInput::Retext(body(b)));
            (common, Retext, None, None, None, None)
        }
        ChangeOpVerb::Replace {
            common,
            title,
            fields: f,
            from_current,
            payload_file,
        } => {
            payload = Some(match payload_file {
                Some(p) => PayloadInput::ReplaceFile(p),
                None => PayloadInput::Replace {
                    title,
                    fields: fields(f),
                    from_current,
                },
            });
            (common, Replace, None, None, None, None)
        }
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
    let report = match super::selected(&common.path, &common.target_pair) {
        Ok(selected) => append(
            &selected,
            &common.change,
            common.op_id.as_deref(),
            op,
            payload,
            common.pin,
        ),
        Err(error) => ChangeOpReport::unavailable(&common.change, format!("{error:#}")),
    };
    render(ctx, report)
}
fn render(ctx: &Context, report: ChangeOpReport) -> anyhow::Result<Option<u8>> {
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
