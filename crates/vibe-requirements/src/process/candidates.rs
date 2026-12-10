specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-084#STATUS-CHANGE-SELECTION");
use super::*;
pub(super) fn candidates<'a>(
    root: &Project,
    manifest: &'a Manifest,
    node: &str,
    bound_target: Option<&Path>,
    qualifier: Option<&str>,
    name: &str,
) -> Result<(Vec<Candidate<'a>>, bool), ProcessError> {
    let mut found = Vec::new();
    let mut closed = false;
    if matches!(name, "" | "." | "..")
        || name.contains(['/', '\\'])
        || !matches!(
            Path::new(name).components().next(),
            Some(Component::Normal(_))
        )
    {
        return Ok((found, closed));
    }
    if qualifier.is_none_or(|q| q == "native")
        && let Ok(id) = ChangeId::parse(name)
        && let Ok(context) = ChangeContext::for_node(manifest, node, None)
    {
        let path = context.directory(&id);
        if let Some(dir) = directory(root, &path)?
            && dir.child_kind(CHANGE_MANIFEST).map_err(project_error)? == Some(ChildKind::Regular)
        {
            match crate::change::lifecycle::state(root, &dir, name) {
                "open" => found.push(Candidate {
                    target: None,
                    path,
                    dir,
                    source: Source::Native(context),
                }),
                "closed" => {
                    closed = ChangeManifest::parse_str(
                        &required_text(root, &dir, CHANGE_MANIFEST)?,
                        &context,
                        &path,
                    )
                    .is_ok();
                }
                _ => (),
            }
        }
    }
    if qualifier == Some("native") {
        return Ok((found, closed));
    }
    for (row, source) in dialect_rows(manifest) {
        if qualifier.is_some_and(|q| q != source.mount) {
            continue;
        }
        let Some(process) = vibe_dialect::edition_process(&source.dialect, &source.edition) else {
            continue;
        };
        let area = match source.dialect.as_str() {
            "openspec" if name != "archive" => "changes",
            "speckit" => "specs",
            _ => continue,
        };
        let source_dir = row.selector().path();
        let path = if source_dir == "." {
            PathBuf::from(area)
        } else {
            Path::new(source_dir).join(area)
        }
        .join(name);
        let target = if row.anchor() == vibe_core::manifest::SourceAnchor::Target {
            let target = bound_target.ok_or_else(|| {
                project_error(
                    r#"anchor = "target" requires --source-dir or a bound stealth checkout"#,
                )
            })?;
            let target = Project::open(target).map_err(project_error)?;
            if target.root_path().starts_with(root.root_path())
                || root.root_path().starts_with(target.root_path())
            {
                return Err(project_error(
                    "target checkout must be disjoint from the Vibe project",
                ));
            }
            Some(target)
        } else {
            None
        };
        if let Some(dir) = directory(target.as_ref().unwrap_or(root), &path)? {
            found.push(Candidate {
                target,
                path,
                dir,
                source: Source::Edition {
                    dialect: &source.dialect,
                    edition: &source.edition,
                    mount: &source.mount,
                    source_dir,
                    process,
                },
            });
        }
    }
    Ok((found, closed))
}
