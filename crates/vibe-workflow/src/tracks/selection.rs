//! Selection binds a product answer to an observation, never to a workflow gate.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-DIALECT-BRIDGE");
use crate::{
    diagnose::Diagnosis,
    error::WorkflowErrorCode::{self as Error, MissingSelection},
    model::WorkflowTrack,
    state::{canonical, sha256},
    trust::TrustStore,
};
use serde::Deserialize;
use specmark::spec;
use vibe_safefs::Project;
type Result<T> = std::result::Result<T, Error>;

pub(crate) fn project_binding(project: &Project) -> Result<String> {
    let token = project.identity_token().map_err(|_| Error::UnsafePath)?;
    Ok(sha256(
        format!("vibe-workflow-selection-project-v1\0{token}").as_bytes(),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnerSelection {
    pub locator: String,
    pub origin_space: String,
    pub preview_sha256: String,
    #[serde(deserialize_with = "Option::deserialize")]
    pub subject_revision: Option<String>,
    /// Import answers name the proposed mapping by its exact full native target URI.
    pub answer: String,
    pub rationale: String,
    signer_id: String,
    signature_hex: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    schema: u32,
    action: String,
    domain: String,
    target: String,
    selection: OwnerSelection,
}
/// A verified product choice. Downstream setup and confirmation are separate gates.
pub struct Selected {
    pub domain: String,
    pub target: String,
    pub selection: OwnerSelection,
}
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-DIALECT-BRIDGE")]
pub fn verify(
    project: &Project,
    track: WorkflowTrack,
    file: &str,
) -> Result<(Selected, Diagnosis)> {
    let read = project
        .read_file_snapshot_bounded(file, 256 * 1024)
        .map_err(|_| MissingSelection)?
        .ok_or(MissingSelection)?;
    let r: Request = serde_json::from_slice(&read.bytes).map_err(|_| MissingSelection)?;
    let s = &r.selection;
    if r.schema != 1
        || r.action != "promote"
        || s.rationale.trim().is_empty()
        || (r.domain != "." && vibe_safefs::split_relative(&r.domain).is_err())
    {
        return Err(MissingSelection);
    }
    let report = crate::diagnose::diagnose_held(project).map_err(|_| MissingSelection)?;
    if track == WorkflowTrack::Adopt {
        let preview = report
            .domains
            .iter()
            .filter_map(|row| row.adopt_preview.as_ref())
            .find(|p| p.cohort == r.domain)
            .ok_or(MissingSelection)?;
        super::adopt::selected_behavior(preview, Some(s))?;
    } else if track == WorkflowTrack::Import {
        let mut previews = report
            .domains
            .iter()
            .filter_map(|row| row.import_preview.as_ref())
            .filter(|p| p.domain == r.domain);
        let preview = previews.next().ok_or(MissingSelection)?;
        if previews.next().is_some()
            || preview.subject_revision != s.subject_revision
            || preview.preview_sha256 != s.preview_sha256
            || s.answer != r.target
        {
            return Err(MissingSelection);
        }
        let count = preview
            .candidates
            .iter()
            .filter(|row| {
                row["mapping"] == "proposed"
                    && row["target"] == r.target
                    && row["locator"] == s.locator
                    && row["origin_space"] == s.origin_space
            })
            .count();
        if count != 1 {
            return Err(MissingSelection);
        }
    } else {
        return Err(MissingSelection);
    }
    let frame = (
        "vibe-workflow-selection-v1",
        &report.project_binding,
        track,
        &r.domain,
        &r.target,
        &s.locator,
        &s.origin_space,
        &s.preview_sha256,
        &s.subject_revision,
        &s.answer,
        &s.rationale,
    );
    let bytes = canonical(&frame).map_err(|_| MissingSelection)?;
    TrustStore::load()
        .and_then(|trust| trust.verify_frame(&bytes, &s.signer_id, &s.signature_hex))
        .map_err(|_| MissingSelection)?;
    Ok((
        Selected {
            domain: r.domain,
            target: r.target,
            selection: r.selection,
        },
        report,
    ))
}
