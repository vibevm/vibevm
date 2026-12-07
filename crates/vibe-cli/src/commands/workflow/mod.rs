//! Translate local delivery arguments into portable kernel requests.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-CLI-SURFACE");
mod compact;
mod decide;
mod deslop;
mod promotion;
mod render;
mod slop;
mod upgrade;
use crate::{
    cli::{WorkflowArgs, WorkflowVerb},
    output::Context,
};
use serde_json::Value;
use std::path::Path;
use vibe_safefs::Project;
use vibe_workflow::{
    control::ProjectPolicy,
    error::{WorkflowErrorCode::*, WorkflowRefusal},
    frontier,
    model::{StorageKind, VerdictInput, WorkflowTrack},
    state::{MutationRequest, NextAction, Operation, Store, session_id, sha256},
};
type Result<T> = std::result::Result<T, WorkflowRefusal>;

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CLI-SURFACE")]
pub fn run(
    ctx: &Context,
    args: WorkflowArgs,
    env: fn(&str) -> Option<String>,
) -> anyhow::Result<Option<u8>> {
    let relay = matches!(args.command, WorkflowVerb::Next { relay: true, .. });
    let mut command = args.command;
    if let WorkflowVerb::Diagnose {
        compact,
        include_import_preview,
        ..
    } = &mut command
    {
        *compact |= !ctx.is_json() && !*include_import_preview;
    }
    let result = execute(&args.path, command, env);
    if relay && let Ok(v) = &result {
        render::relay(&args.path, v)?;
    }
    let regression = result
        .as_ref()
        .is_ok_and(|v| v["code"] == RatchetRegression.as_str());
    Ok(render::report(ctx, result)?.or(regression.then_some(1)))
}
fn open(path: &Path) -> Result<Project> {
    Project::open(&std::path::absolute(path).map_err(|_| UnsafePath)?)
        .map_err(|_| UnsafePath.into())
}
fn request(
    session_id: String,
    step: Option<String>,
    generation: Option<u64>,
    op: Operation,
) -> MutationRequest {
    MutationRequest {
        schema: 1,
        session_id,
        expected_predecessor: step,
        issued_generation: generation,
        op,
    }
}
fn generation(view: &Value) -> Result<u64> {
    view["generation"].as_u64().ok_or(InvalidState.into())
}
fn parse_verdict_input(raw: Option<String>) -> Result<Option<VerdictInput>> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let parsed: VerdictInput = if let Some(path) = raw.strip_prefix('@') {
        if path.is_empty() {
            return Err(InvalidState.into());
        }
        let bytes = std::fs::read(path).map_err(|_| PrerequisiteMissing)?;
        serde_json::from_slice(&bytes).map_err(|_| InvalidState)?
    } else {
        serde_json::from_str(&raw).map_err(|_| InvalidState)?
    };
    parsed.validate()?;
    Ok(Some(parsed))
}
fn destination_id(storage: StorageKind) -> String {
    match storage {
        StorageKind::Private => "private",
        StorageKind::Shared => "shared",
        StorageKind::Custom => "custom",
    }
    .into()
}
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONTROL-LEVELS")]
fn execute(path: &Path, verb: WorkflowVerb, env: fn(&str) -> Option<String>) -> Result<Value> {
    use WorkflowVerb::*;
    let project = open(path)?;
    let dest = match &verb {
        Start {
            destination,
            storage,
            ..
        } => {
            if (*storage == StorageKind::Custom) != destination.is_some() {
                return Err(UnsafePath.into());
            }
            destination
        }
        List { destination }
        | Status { destination, .. }
        | Move { destination, .. }
        | Decide { destination, .. }
        | Next { destination, .. } => destination,
        Diagnose {
            domain,
            compact: short,
            ..
        } => {
            let diagnosis =
                vibe_workflow::diagnose::diagnose_held_domain(&project, domain.as_deref())?;
            return if *short {
                Ok(compact::view(&diagnosis))
            } else {
                serde_json::to_value(diagnosis).map_err(|_| InvalidState.into())
            };
        }
        Slop { .. } => return slop::scan(&project, &verb, env),
    };
    let grant = dest.as_deref().map(open).transpose()?;
    let mut store = Store::new(&project);
    if let Some(g) = &grant {
        store = store.with_grant("custom", g);
    }
    let today = chrono::Local::now().date_naive().to_string();
    match verb {
        Start {
            track,
            creation_key,
            control_level,
            storage,
            request: file,
            ..
        } => {
            if matches!(track, WorkflowTrack::Import | WorkflowTrack::Adopt) || file.is_some() {
                return promotion::start(
                    &project,
                    &store,
                    track,
                    file.as_deref(),
                    creation_key,
                    control_level,
                    storage,
                );
            }
            if !matches!(
                track,
                WorkflowTrack::Bridge | WorkflowTrack::Deslop | WorkflowTrack::Upgrade
            ) {
                return Err(UnsupportedTrack.into());
            }
            let control_level = ProjectPolicy::load(&project)?.level(control_level, None)?;
            frontier::start(
                &store,
                &request(
                    session_id(&creation_key)?,
                    None,
                    None,
                    Operation::Start {
                        creation_key,
                        track,
                        control_level,
                        storage,
                        destination_id: destination_id(storage),
                    },
                ),
            )
        }
        List { .. } => store.list(),
        Status { session, .. } => store.status(&session),
        Move {
            session,
            to,
            step,
            issued_generation,
            ..
        } => {
            if to == StorageKind::Custom && grant.is_none() {
                return Err(UnsafePath.into());
            }
            let n = generation(&store.status(&session)?)?;
            store.move_session(
                &request(
                    session,
                    Some(step),
                    Some(issued_generation),
                    Operation::Move {
                        storage: to,
                        destination_id: destination_id(to),
                    },
                ),
                n,
            )
        }
        Decide {
            session,
            step,
            issued_generation,
            actor,
            confirm_digest,
            proof,
            ..
        } => {
            let view = store.status(&session)?;
            let bytes =
                std::fs::read(proof.ok_or(ApprovalRequired)?).map_err(|_| ApprovalRequired)?;
            let req = decide::request(
                session,
                step,
                issued_generation,
                actor,
                confirm_digest,
                &view,
                &bytes,
            )?;
            frontier::submit_decision(&store, &req, generation(&view)?, &bytes, &today)
        }
        Next {
            session,
            ack,
            evidence,
            verdict_input,
            issued_generation,
            adopt_import,
            commit_digest,
            ..
        } => {
            let view = store.status(&session)?;
            let n = generation(&view)?;
            if adopt_import {
                let req = request(
                    session,
                    view["step_id"].as_str().map(str::to_owned),
                    issued_generation,
                    Operation::Adopt {
                        imported_commit_sha256: commit_digest.ok_or(InvalidState)?,
                    },
                );
                return store.adopt_import(&req, n, None, None);
            }
            if ack.is_none() {
                return if issued_generation.is_none() && verdict_input.is_none() {
                    Ok(view)
                } else {
                    Err(InvalidState.into())
                };
            }
            if !view["pending_token"].is_null() {
                return Err(ApprovalRequired.into());
            }
            let bytes =
                std::fs::read(evidence.ok_or(InvalidState)?).map_err(|_| PrerequisiteMissing)?;
            let verdict_input = parse_verdict_input(verdict_input)?;
            let req = request(
                session,
                ack,
                issued_generation,
                Operation::Next {
                    action: NextAction::Ack,
                    evidence_sha256: Some(sha256(&bytes)),
                    selections: Default::default(),
                    verdict_input,
                },
            );
            if req.expected_predecessor.as_deref()
                == Some(vibe_workflow::tracks::deslop::release::APPLY)
            {
                return deslop::apply_ack(&store, &req, n, &bytes, &today);
            }
            frontier::next_with_upgrade(
                &store,
                &req,
                n,
                Some(&bytes),
                &today,
                Some(&upgrade::Local(env)),
            )
        }
        Diagnose { .. } | Slop { .. } => Err(InvalidState.into()),
    }
}
