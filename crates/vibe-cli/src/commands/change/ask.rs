//! `vibe change ask`: append one question to change.toml.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-QUESTIONS");

use super::{
    home::change_home,
    questions::{QuestionRow, question_rows},
};
use crate::{cli::ChangeAskArgs, output::Context};
use anyhow::{Result, bail};
use vibe_core::manifest::change::ChangeManifest;
use vibe_requirements::change::{capture_origin, read_saved_change};

#[derive(serde::Serialize)]
struct AskReport {
    change_id: String,
    question_id: String,
}

fn next_id(rows: &[QuestionRow]) -> Result<String> {
    let max = rows
        .iter()
        .filter_map(|row| {
            let digits = row.id.strip_prefix("q-")?;
            if !digits.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            digits.parse::<u32>().ok()
        })
        .max()
        .unwrap_or_default();
    let n = max.checked_add(1).ok_or_else(|| anyhow::anyhow!("violates REQ spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-QUESTIONS: question ids exhausted; fix surface: change.toml"))?;
    Ok(format!("q-{n}"))
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-QUESTIONS")]
pub(super) fn run(ctx: &Context, args: ChangeAskArgs) -> Result<()> {
    let home = change_home(&args.path, &args.target_pair)?;
    let saved = read_saved_change(
        &home.selected_root,
        home.context.selected_node(),
        None,
        &args.id,
    )?;
    let id = next_id(&question_rows(&saved.manifest)?)?;
    let about_sha256 = if let Some(about) = &args.about {
        if !saved
            .manifest
            .origins()
            .iter()
            .flat_map(|origin| &origin.documents)
            .any(|doc| doc.address == *about)
        {
            bail!(
                "violates REQ spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-QUESTIONS: --about must be one of this change's origin document addresses; fix surface: the --about value"
            );
        }
        Some(capture_origin(&home.world_root, &home.consumer, about)?.document_sha256)
    } else {
        None
    };
    let row = QuestionRow {
        id,
        text: args.text,
        asked_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        about: args.about,
        about_sha256,
    };
    let mut text = String::from_utf8(saved.manifest_bytes)?;
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str("\n[[metadata.questions]]\n");
    text.push_str(&toml::to_string(&row)?);
    let dir = saved.manifest.directory();
    ChangeManifest::parse_str(&text, &home.context, dir)?;
    vibe_safefs::Project::open(&home.selected_root)?
        .write_atomic(
            &vibe_core::machine_json_path(&dir.join("change.toml")),
            text.as_bytes(),
        )
        .map_err(vibe_safefs::PublishError::into_report)?;
    if ctx.is_json() {
        ctx.emit_json(&AskReport {
            change_id: args.id,
            question_id: row.id,
        })?;
    } else {
        println!("asked {}", row.id);
    }
    Ok(())
}
