//! Read workflow reports without acquiring a mutation lease or issuing a step.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS");
use super::{ReadTool, Report};
use crate::{ToolError, tools::args::decode_args, workflow_grant::WorkflowGrant};
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use std::path::{Path, PathBuf};
use vibe_safefs::ChildKind;
use vibe_workflow::{
    error::{
        WorkflowErrorCode::{InvalidState, UnsafePath},
        WorkflowRefusal,
    },
    model::AutoControlMode,
    slop::ratchet,
};

fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Status {
    session: String,
    #[serde(default, deserialize_with = "present")]
    destination: Option<PathBuf>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Diagnose {
    #[serde(default, deserialize_with = "present")]
    domain: Option<PathBuf>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Slop {
    #[serde(default, deserialize_with = "present")]
    auto_control: Option<AutoControlMode>,
    #[serde(default, deserialize_with = "present")]
    baseline: Option<PathBuf>,
    #[serde(default, deserialize_with = "present")]
    scope: Option<PathBuf>,
}

// Check the existing prefix through held directories; an absent selection isn't an escape.
pub(super) fn check_path(grant: &WorkflowGrant, path: &Path) -> Result<(), WorkflowRefusal> {
    let root = grant.project()?;
    if path == Path::new(".") || path == root.root_path() {
        return Ok(());
    }
    let rel = path
        .strip_prefix(root.root_path())
        .unwrap_or(path)
        .to_str()
        .ok_or(UnsafePath)?;
    let (parents, leaf) = vibe_safefs::split_relative(rel).map_err(|_| UnsafePath)?;
    if let Some(dir) = root
        .dir_if_present(&parents.iter().map(String::as_str).collect::<Vec<_>>())
        .map_err(|_| UnsafePath)?
        && matches!(
            dir.child_kind(&leaf).map_err(|_| UnsafePath)?,
            Some(ChildKind::Link | ChildKind::Special)
        )
    {
        return Err(UnsafePath.into());
    }
    Ok(())
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS")]
pub(super) fn run(
    tool: ReadTool,
    args: &Value,
    grant: &WorkflowGrant,
) -> Result<Report, ToolError> {
    Ok(match tool {
        ReadTool::Status => {
            let Status {
                session,
                destination,
            } = decode_args(args)?;
            grant.with_store(destination.as_deref(), |store| store.status(&session))
        }
        ReadTool::Diagnose => {
            let Diagnose { domain } = decode_args(args)?;
            diagnose(grant, domain)
        }
        ReadTool::Slop => slop(grant, decode_args(args)?),
    })
}

fn diagnose(grant: &WorkflowGrant, domain: Option<PathBuf>) -> Report {
    let root = grant.project()?;
    let domain_str = if let Some(path) = &domain {
        check_path(grant, path)?;
        Some(path.to_str().ok_or(UnsafePath)?)
    } else {
        None
    };
    serde_json::to_value(vibe_workflow::diagnose::diagnose_held_domain(
        root, domain_str,
    )?)
    .map_err(|_| InvalidState.into())
}

fn slop(grant: &WorkflowGrant, args: Slop) -> Report {
    let root = grant.project()?;
    for path in [&args.baseline, &args.scope].into_iter().flatten() {
        check_path(grant, path)?;
    }
    let scope = args
        .scope
        .as_deref()
        .map(|p| p.to_str().ok_or(UnsafePath))
        .transpose()?
        .unwrap_or(".");
    let baseline = args
        .baseline
        .as_deref()
        .map(|p| p.to_str().ok_or(UnsafePath))
        .transpose()?;
    Ok(ratchet::scan(
        root,
        scope,
        args.auto_control,
        baseline,
        None,
    )?)
}
