//! Read-only views of recorded invocations. A liveness projection is not a retry decision.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-073#OPERATION-QUERY");

use crate::{
    cli::{OperationsArgs, OperationsCommand},
    composition::operation,
    output,
};
use anyhow::{Result, anyhow, bail};
use specmark::spec;
use vibe_wire::generated::{operation_record::State, operations_listing::OperationsListing};

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-073#OPERATION-QUERY")]
pub fn run(ctx: &output::Context, args: OperationsArgs) -> Result<()> {
    let home = operation::record_home().ok_or_else(|| anyhow!("the Vibe settings root is unavailable; set VIBE_SETTINGS or make the user home resolvable"))?;
    let machine = vibe_lifecycle::LeaseHolder::current().machine;
    match args.command {
        OperationsCommand::Show { id } => {
            if !operation::valid_id(&id) {
                bail!("operation id `{id}` must be 1 to 64 characters from A-Z, a-z, 0-9, - and _");
            }
            let path = operation::record_path(home, &id);
            let record = operation::read(&path, home)
                .map_err(|e| anyhow!("cannot read the operation record `{}`: {e}", path.display()))?
                .ok_or_else(|| {
                    anyhow!("no operation `{id}` is recorded under `{}`", home.display())
                })?;
            let r = operation::observed(record, &machine);
            if ctx.is_json() {
                return ctx.emit_json(&r);
            }
            ctx.block(&format!("{}  {}\nmachine {}\nhome {}\npid {}\nstarted {}\nended {}\nexit {}\ncommand vibe {}", r.id, state(&r.state)?, r.machine, r.home, r.pid, r.started, r.ended.as_deref().unwrap_or("-"), r.exit_code.map_or_else(|| "-".into(), |code| code.to_string()), r.argv.join(" ")));
        }
        OperationsCommand::List => {
            let mut rows: Vec<_> = operation::all(home)?
                .into_iter()
                .map(|r| operation::observed(r, &machine))
                .collect();
            // Sort instants, not their spellings: RFC 3339 permits offsets and fractions.
            rows.sort_by_cached_key(|r| {
                std::cmp::Reverse((
                    chrono::DateTime::parse_from_rfc3339(&r.started).ok(),
                    r.id.clone(),
                ))
            });
            if ctx.is_json() {
                let operations = rows
                    .into_iter()
                    .map(|r| serde_json::from_value(serde_json::to_value(r)?))
                    .collect::<Result<_, serde_json::Error>>()?;
                return ctx.emit_json(&OperationsListing {
                    protocol: "vibe-operations/1".into(),
                    home: home.display().to_string(),
                    machine,
                    operations,
                });
            }
            if rows.is_empty() {
                ctx.block(&format!("no operations recorded under {}", home.display()));
            } else {
                let lines = rows
                    .iter()
                    .map(|r| {
                        Ok(format!(
                            "{}  {}  {}  vibe {}",
                            r.id,
                            state(&r.state)?,
                            r.started,
                            r.argv.join(" ")
                        ))
                    })
                    .collect::<Result<Vec<_>>>()?;
                ctx.block(&lines.join("\n"));
            }
        }
    }
    Ok(())
}

fn state(s: &State) -> Result<String> {
    serde_json::to_value(s)?
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| anyhow!("invalid operation state"))
}
