//! `vibe change questions`: questions kept in a change's metadata.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-QUESTIONS");

use super::home::{ChangeHome, change_home};
use crate::{cli::ChangeQuestionsArgs, output::Context};
use anyhow::Result;
use vibe_core::manifest::change::{ChangeDocumentRole, ChangeManifest};
use vibe_requirements::change::{capture_origin, read_saved_change};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct QuestionRow {
    pub id: String,
    pub text: String,
    pub asked_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about_sha256: Option<String>,
}

pub(super) fn question_rows(manifest: &ChangeManifest) -> Result<Vec<QuestionRow>> {
    match manifest.metadata().get("questions") {
        None => Ok(Vec::new()),
        Some(value) => value.clone().try_into::<Vec<QuestionRow>>().map_err(|_| anyhow::anyhow!("violates REQ spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-QUESTIONS: metadata.questions is not a question list; fix surface: change.toml")),
    }
}

pub(super) fn answer_path(qid: &str) -> String {
    format!("refinements/{qid}.md")
}

#[derive(serde::Serialize)]
struct QuestionsReport {
    change_id: String,
    questions: Vec<QuestionReport>,
}

#[derive(serde::Serialize)]
struct QuestionReport {
    id: String,
    text: String,
    about: Option<String>,
    state: &'static str,
    answer: Option<String>,
}

fn report_question(
    home: &ChangeHome,
    manifest: &ChangeManifest,
    row: QuestionRow,
) -> QuestionReport {
    let path = answer_path(&row.id);
    let answered = manifest
        .documents()
        .iter()
        .any(|doc| doc.role == ChangeDocumentRole::Refinement && doc.path == path);
    let state = if answered {
        "answered"
    } else if let Some(about) = &row.about {
        let current = row.about_sha256.as_ref().is_some_and(|sha| {
            capture_origin(&home.world_root, &home.consumer, about)
                .is_ok_and(|c| c.document_sha256 == *sha)
        });
        if current { "open" } else { "stale" }
    } else {
        "open"
    };
    QuestionReport {
        id: row.id,
        text: row.text,
        about: row.about,
        state,
        answer: answered.then_some(path),
    }
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-QUESTIONS")]
pub(super) fn run(ctx: &Context, args: ChangeQuestionsArgs) -> Result<()> {
    let home = change_home(&args.path, &args.target_pair)?;
    let saved = read_saved_change(
        &home.selected_root,
        home.context.selected_node(),
        None,
        &args.id,
    )?;
    let questions = question_rows(&saved.manifest)?
        .into_iter()
        .map(|row| report_question(&home, &saved.manifest, row))
        .collect();
    let report = QuestionsReport {
        change_id: args.id,
        questions,
    };
    if ctx.is_json() {
        return ctx.emit_json(&report);
    }
    for q in report.questions {
        println!("{}  {}  {}", q.id, q.state, q.text);
    }
    Ok(())
}
