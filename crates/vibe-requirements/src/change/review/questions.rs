specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-OPEN-QUESTIONS");

use crate::change::{capture_origin, evaluation::EvaluationSource};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use vibe_core::manifest::change::ChangeDocumentRole;
use vibe_spec::SelfCoordinate;
use vibe_workspace::SelectedWorkspace;

/// An unanswered question in the order declared by the change.
#[derive(Serialize, Debug, Clone, Eq, PartialEq)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-OPEN-QUESTIONS"
)]
pub struct OpenQuestion {
    pub id: String,
    pub text: String,
    pub about: Option<String>,
    pub state: String,
}

/// The held manifest contains question metadata that cannot be decoded.
#[derive(Debug, thiserror::Error)]
#[error(
    "violates REQ spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-OPEN-QUESTIONS: {field}: {detail}; fix surface: change.toml"
)]
pub struct QuestionMetadataError {
    pub field: &'static str,
    pub detail: String,
}

#[derive(Deserialize)]
struct QuestionRow {
    id: String,
    text: String,
    #[serde(rename = "asked_at")]
    _asked_at: String,
    about: Option<String>,
    about_sha256: Option<String>,
}

/// Read questions from the held change; only their origin captures are checked
/// against the currently installed world. An unavailable capture is stale.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-OPEN-QUESTIONS"
)]
pub fn open_questions(
    selected: &SelectedWorkspace,
    source: &EvaluationSource,
) -> Result<Vec<OpenQuestion>, QuestionMetadataError> {
    let EvaluationSource::Native(model) = source else {
        return Ok(Vec::new());
    };
    let manifest = &model.manifest;
    let Some(value) = manifest.metadata().get("questions") else {
        return Ok(Vec::new());
    };
    let rows = value
        .clone()
        .try_into::<Vec<QuestionRow>>()
        .map_err(|err| QuestionMetadataError {
            field: "metadata.questions",
            detail: err.to_string(),
        })?;
    let refinements: HashSet<_> = manifest
        .documents()
        .iter()
        .filter(|doc| doc.role == ChangeDocumentRole::Refinement)
        .map(|doc| doc.path.as_str())
        .collect();
    let coord = manifest.coordinate();
    let (group, name) = coord
        .split_once('/')
        .map_or((None, coord), |(g, n)| (Some(g.to_owned()), n));
    let consumer = SelfCoordinate::new(group, name.to_owned());
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            if refinements.contains(format!("refinements/{}.md", row.id).as_str()) {
                return None;
            }
            let open = row.about.as_ref().is_none_or(|address| {
                row.about_sha256.as_ref().is_some_and(|sha| {
                    capture_origin(&selected.workspace.root, &consumer, address)
                        .is_ok_and(|capture| capture.document_sha256 == *sha)
                })
            });
            Some(OpenQuestion {
                id: row.id,
                text: row.text,
                about: row.about,
                state: if open { "open" } else { "stale" }.into(),
            })
        })
        .collect())
}
