//! `vibe change new`: scaffold a change directory from an installed origin.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-SCAFFOLD");

use crate::{cli::ChangeNewArgs, output::Context};
use anyhow::Result;
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};
use vibe_core::manifest::change::{CHANGES_DIR, ChangeId, ChangeManifest};
use vibe_requirements::change::{OriginCapture, capture_origin};
use vibe_safefs::{ExclusiveChildError, Project, PublishError};

#[derive(serde::Serialize)]
struct NewReport {
    change_id: String,
    directory: String,
    files: Vec<&'static str>,
}

fn generated_id(from: &str, title: &str) -> Result<String> {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let seed = format!("{nanos}:{}:{from}:{title}", std::process::id());
    let hex = format!("{:x}", Sha256::digest(seed.as_bytes()));
    Ok(format!("chg-{}", &hex[..32]))
}

fn title_slug(title: &str) -> String {
    let slug = title
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if slug.is_empty() {
        "change".into()
    } else {
        slug
    }
}

fn manifest_text(
    id: &ChangeId,
    slug: String,
    title: &str,
    from: &str,
    capture: &OriginCapture,
) -> String {
    let title = toml::Value::String(title.into());
    let slug = toml::Value::String(slug);
    let from = toml::Value::String(from.into());
    format!(
        r#"schema = 1

[change]
id = "{}"
selected_node = "."
slug = {slug}
title = {title}

[[origins]]
package = "{}"
manifest_sha256 = "{}"

[[origins.documents]]
address = {from}
sha256 = "{}"

[[documents]]
role = "intent"
path = "intent.md"
normative = true
input = true

[[documents]]
role = "acceptance"
path = "acceptance.md"
normative = true
input = true
"#,
        id.as_str(),
        capture.package,
        capture.manifest_sha256,
        capture.document_sha256
    )
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-SCAFFOLD")]
pub(super) fn run(ctx: &Context, args: ChangeNewArgs) -> Result<()> {
    let home = super::home::change_home(&args.path)?;
    let id = match args.id {
        Some(id) => id,
        None => generated_id(&args.from, &args.title)?,
    };
    let change_id = ChangeId::parse(&id)?;
    let directory = home.context.directory(&change_id);
    let capture = capture_origin(&home.world_root, &home.consumer, &args.from)?;
    let slug = args.slug.unwrap_or_else(|| title_slug(&args.title));
    let toml_text = manifest_text(&change_id, slug, &args.title, &args.from, &capture);
    let intent = format!(
        "# {}\n\nOrigin: {} ({})\n\nDescribe the intended change here.\n",
        args.title, args.from, capture.package
    );
    let acceptance = format!(
        "# Acceptance: {}\n\n- [ ] Describe how a reviewer confirms the change.\n",
        args.title
    );
    ChangeManifest::parse_str(&toml_text, &home.context, &directory)?;

    let project = Project::open(&home.selected_root)?;
    let parent_text = vibe_core::machine_json_path(&home.context.spec_root().join(CHANGES_DIR));
    let parent = project.dir(&parent_text.split('/').collect::<Vec<_>>(), true)?;
    let dir_text = vibe_core::machine_json_path(&directory);
    let dir = match parent.create_child_exclusive(change_id.as_str()) {
        Ok(dir) => dir,
        Err(ExclusiveChildError::NotCreated(source)) => anyhow::bail!(
            "violates REQ spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-SCAFFOLD: change directory {dir_text} already exists or cannot be created: {source}; fix surface: choose another --id"
        ),
        Err(ExclusiveChildError::CreatedNotReopened { path, source }) => anyhow::bail!(
            "violates REQ spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-SCAFFOLD: created {} but could not reopen it: {source}; fix surface: inspect and remove that directory",
            path.display()
        ),
    };
    let files = [
        ("intent.md", intent),
        ("acceptance.md", acceptance),
        ("change.toml", toml_text),
    ];
    for (name, text) in &files {
        project
            .publish_new_in(&dir, name, text.as_bytes())
            .map_err(PublishError::into_report)?;
    }
    if ctx.is_json() {
        ctx.emit_json(&NewReport {
            change_id: id,
            directory: dir_text,
            files: files.into_iter().map(|(name, _)| name).collect(),
        })?;
    } else {
        println!("created change {id} at {dir_text}");
    }
    Ok(())
}
