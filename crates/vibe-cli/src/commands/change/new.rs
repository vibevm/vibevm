//! `vibe change new`: scaffold a local change or capture installed origin citations.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-SCAFFOLD");

use crate::{cli::ChangeNewArgs, output::Context};
use anyhow::Result;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::time::{SystemTime, UNIX_EPOCH};
use vibe_core::manifest::change::{
    CHANGES_DIR, ChangeId, ChangeManifest, ChangeOrigin, ChangeOriginDocument,
};
use vibe_requirements::change::capture_origin;
use vibe_safefs::{ExclusiveChildError, Project, PublishError};

#[derive(serde::Serialize)]
struct NewReport {
    change_id: String,
    directory: String,
    files: Vec<&'static str>,
}

fn generated_id(origins: &[ChangeOrigin], title: &str) -> Result<String> {
    let from = origins
        .iter()
        .flat_map(|origin| &origin.documents)
        .map(|doc| doc.address.as_str())
        .collect::<Vec<_>>()
        .join("\n");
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

fn capture_origins(
    home: &super::home::ChangeHome,
    addresses: Vec<String>,
) -> Result<Vec<ChangeOrigin>> {
    let mut origins = BTreeMap::new();
    let mut file_digests = BTreeMap::new();
    for address in addresses.into_iter().collect::<BTreeSet<_>>() {
        let capture = capture_origin(&home.world_root, &home.consumer, &address)?;
        let digest = file_digests
            .entry((capture.package.clone(), capture.document_path))
            .or_insert(capture.document_sha256.clone());
        let origin = origins
            .entry(capture.package.clone())
            .or_insert_with(|| ChangeOrigin {
                package: capture.package,
                manifest_sha256: capture.manifest_sha256.clone(),
                documents: Vec::new(),
            });
        anyhow::ensure!(
            origin.manifest_sha256 == capture.manifest_sha256 && *digest == capture.document_sha256,
            "violates REQ spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-SCAFFOLD: inconsistent installed digests for {address}; fix surface: verify the installed slot and retry"
        );
        origin.documents.push(ChangeOriginDocument {
            address,
            sha256: capture.document_sha256,
        });
    }
    Ok(origins.into_values().collect())
}

fn manifest_text(
    id: &ChangeId,
    selected_node: &str,
    slug: String,
    title: &str,
    origins: &[ChangeOrigin],
) -> String {
    let title = toml::Value::String(title.into());
    let slug = toml::Value::String(slug);
    let selected_node = toml::Value::String(selected_node.into());
    let mut text = String::from("schema = 1\n");
    if origins.is_empty() {
        text.push_str("# Local changes require vibe >= 1.0.14.\norigins = []\n");
    }
    text.push_str(&format!("\n[change]\nid = \"{}\"\nselected_node = {selected_node}\nslug = {slug}\ntitle = {title}\n", id.as_str()));
    for origin in origins {
        text.push_str(&format!(
            "\n[[origins]]\npackage = \"{}\"\nmanifest_sha256 = \"{}\"\n",
            origin.package, origin.manifest_sha256
        ));
        for doc in &origin.documents {
            let address = toml::Value::String(doc.address.clone());
            text.push_str(&format!(
                "\n[[origins.documents]]\naddress = {address}\nsha256 = \"{}\"\n",
                doc.sha256
            ));
        }
    }
    text.push_str(
        r#"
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
    );
    text
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-SCAFFOLD")]
pub(super) fn run(ctx: &Context, args: ChangeNewArgs) -> Result<()> {
    let home = super::home::change_home(&args.path)?;
    let origins = capture_origins(&home, args.from)?;
    let id = match args.id {
        Some(id) => id,
        None => generated_id(&origins, &args.title)?,
    };
    let change_id = ChangeId::parse(&id)?;
    let directory = home.context.directory(&change_id);
    let slug = args.slug.unwrap_or_else(|| title_slug(&args.title));
    let toml_text = manifest_text(
        &change_id,
        home.context.selected_node(),
        slug,
        &args.title,
        &origins,
    );
    let mut intent = format!("# {}\n\n", args.title);
    for origin in &origins {
        for doc in &origin.documents {
            intent.push_str(&format!("Origin: {} ({})\n", doc.address, origin.package));
        }
    }
    if !origins.is_empty() {
        intent.push('\n');
    }
    intent.push_str("Describe the intended change here.\n");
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
