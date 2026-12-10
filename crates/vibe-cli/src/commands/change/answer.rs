//! `vibe change answer`: an answer is a normative refinement document.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-QUESTIONS");

use super::{
    home::change_home,
    questions::{answer_path, question_rows},
};
use crate::{cli::ChangeAnswerArgs, output::Context};
use anyhow::{Result, bail};
use vibe_core::manifest::change::ChangeManifest;
use vibe_requirements::change::read_saved_change;
use vibe_safefs::{Project, PublishError};

#[derive(serde::Serialize)]
struct AnswerReport {
    change_id: String,
    question_id: String,
    path: String,
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-QUESTIONS")]
pub(super) fn run(ctx: &Context, args: ChangeAnswerArgs) -> Result<()> {
    let home = change_home(&args.path, &args.target_pair)?;
    let saved = read_saved_change(
        &home.selected_root,
        home.context.selected_node(),
        None,
        &args.id,
    )?;
    let qid = args.question;
    let Some(row) = question_rows(&saved.manifest)?
        .into_iter()
        .find(|row| row.id == qid)
    else {
        bail!(
            "violates REQ spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-QUESTIONS: unknown question {qid}; fix surface: an id listed by vibe change questions"
        );
    };
    let path = answer_path(&qid);
    if saved
        .manifest
        .documents()
        .iter()
        .any(|doc| doc.path == path)
    {
        bail!(
            "violates REQ spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-QUESTIONS: question {qid} is already answered; fix surface: edit the refinement document"
        );
    }

    let project = Project::open(&home.selected_root)?;
    let directory = saved.manifest.directory();
    let dir_text = vibe_core::machine_json_path(directory);
    let mut parts: Vec<_> = dir_text.split('/').collect();
    parts.push("refinements");
    let dir = project.dir(&parts, true)?;
    let body = format!(
        "# Answer to {qid}\n\nQuestion: {}\n\n{}\n",
        row.text, args.text
    );
    project
        .publish_new_in(&dir, &format!("{qid}.md"), body.as_bytes())
        .map_err(PublishError::into_report)?;

    let mut manifest = String::from_utf8(saved.manifest_bytes)?;
    if !manifest.ends_with('\n') {
        manifest.push('\n');
    }
    let quoted = toml::Value::String(path.clone());
    manifest.push_str(&format!(
        "\n[[documents]]\nrole = \"refinement\"\npath = {quoted}\nnormative = true\ninput = true\n"
    ));
    ChangeManifest::parse_str(&manifest, &home.context, directory)?;
    project
        .write_atomic(
            &vibe_core::machine_json_path(&directory.join("change.toml")),
            manifest.as_bytes(),
        )
        .map_err(PublishError::into_report)?;
    if ctx.is_json() {
        ctx.emit_json(&AnswerReport {
            change_id: args.id,
            question_id: qid,
            path,
        })?;
    } else {
        println!("answered {qid} in {path}");
    }
    Ok(())
}
