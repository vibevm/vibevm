specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-SELECTION");
use super::{ChangeManifest, ProcessError, project_error};
use std::path::Path;
use vibe_core::manifest::{change::ChangeDocument, process_name_is_valid};
use vibe_dialect::{
    Process,
    process::authored::{self, ProcessFileError},
};
use vibe_safefs::{Pinned, Project, identity_key};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum ProcessSelection {
    Change(String),
    Project(String),
    BuiltIn(String),
}

/// Pick the name and its origin without looking up any process definitions.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-SELECTION")]
pub(super) fn select(
    change: Option<&ChangeManifest>,
    project: Option<&str>,
    builtin: &str,
) -> Result<ProcessSelection, ProcessError> {
    if let Some(value) = change.and_then(|c| c.metadata().get("process")) {
        let name = value
            .as_str()
            .ok_or_else(|| project_error("syntax: metadata.process"))?;
        if !name.is_empty() {
            return Ok(ProcessSelection::Change(name.to_owned()));
        }
    }
    Ok(match project.filter(|name| !name.is_empty()) {
        Some(name) => ProcessSelection::Project(name.to_owned()),
        None => ProcessSelection::BuiltIn(builtin.to_owned()),
    })
}

/// Check the whole listing: an exact entry does not excuse a folded sibling.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-FILE"
)]
pub(super) fn exact_child(names: &[String], wanted: &str) -> Result<bool, ProcessError> {
    let key = identity_key(wanted);
    let mut found = false;
    for name in names {
        if name == wanted {
            found = true;
        } else if identity_key(name) == key {
            return Err(project_error(format!(
                "process path component `{wanted}` aliases `{name}`"
            )));
        }
    }
    Ok(found)
}

/// Absence is established by enumeration alone. Once observed, a component
/// must open through that same held parent, even if it has since disappeared.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-FILE"
)]
fn definition_bytes(
    project: &Project,
    mut parent: Pinned,
    path: &str,
) -> Result<Option<Vec<u8>>, ProcessError> {
    let mut parts = path.split('/').peekable();
    while let Some(part) = parts.next() {
        if !exact_child(&project.child_names(&parent).map_err(project_error)?, part)? {
            return Ok(None);
        }
        if parts.peek().is_none() {
            let bytes = project
                .read_source_bytes_in(&parent, part)
                .map_err(project_error)?
                .ok_or_else(|| project_error(format!("process file `{path}` disappeared")))?;
            return Ok(Some(bytes));
        }
        parent = parent.open_child(part).map_err(project_error)?;
    }
    Err(project_error("empty process path"))
}

/// Resolve an explicit definition in tier order. The flag records built-in
/// provenance, not a comparison of the resolved definition's name.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-RESOLUTION")]
pub(super) fn resolve(
    selection: ProcessSelection,
    builtin: Process,
    change: &str,
    documents: Option<&[ChangeDocument]>,
    project_root: &Path,
    workspace_root: &Path,
) -> Result<(Process, bool), ProcessError> {
    let name = match selection {
        ProcessSelection::BuiltIn(_) => return Ok((builtin, true)),
        ProcessSelection::Project(name) | ProcessSelection::Change(name) => name,
    };
    if !process_name_is_valid(&name) {
        return Err(ProcessFileError {
            code: "syntax",
            field: "name".into(),
        }
        .into());
    }
    let parse = |bytes: Vec<u8>| {
        let text = std::str::from_utf8(&bytes).map_err(project_error)?;
        Ok((authored::parse(&name, text, documents)?, false))
    };
    let project = Project::open(project_root).map_err(project_error)?;
    let path = format!("vibevm/vibespecs/processes/{name}.toml");
    if let Some(bytes) =
        definition_bytes(&project, project.root_dir().map_err(project_error)?, &path)?
    {
        return parse(bytes);
    }
    let workspace = Project::open(workspace_root).map_err(project_error)?;
    let mut owners: Vec<_> = vibe_workspace::installed_flows::installed_flows(&workspace)
        .map_err(project_error)?
        .into_iter()
        .filter_map(|flow| {
            let declaration = flow
                .manifest
                .processes
                .into_iter()
                .find(|row| row.name == name)?;
            Some((flow.coordinate, flow.root, declaration.path))
        })
        .collect();
    if owners.len() == 1
        && let Some((coordinate, slot, path)) = owners.pop()
    {
        let bytes = definition_bytes(&workspace, slot, &path)?.ok_or_else(|| {
            project_error(format!("missing process file `{path}` in {coordinate}"))
        })?;
        return parse(bytes);
    }
    if owners.is_empty() && name == builtin.name {
        return Ok((builtin, true));
    }
    let mut matches: Vec<_> = owners
        .into_iter()
        .map(|(coordinate, _, _)| coordinate)
        .collect();
    matches.sort();
    Err(ProcessError::Unknown {
        change: change.into(),
        name,
        matches,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::process_status;
    use std::fs;
    use vibe_core::manifest::{
        Manifest,
        change::{CHANGE_MANIFEST, ChangeContext, ChangeId, NormativeInput},
    };

    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-SELECTION")]
    fn process_selection_records_origin_without_identity_input() {
        const PROJECT: &str =
            "[project]\ngroup=\"org.fixture\"\nname=\"alpha\"\nversion=\"1.0.0\"\n";
        const CHANGE: &str = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../formats/corpora/change-manifest/e1/valid/representative.toml"
        ));
        const ID: &str = "chg-0123456789abcdef0123456789abcdef";

        let root = tempfile::tempdir().unwrap();
        let manifest_path = root.path().join("vibe.toml");
        Manifest::parse_str(PROJECT)
            .unwrap()
            .write(&manifest_path)
            .unwrap();
        assert!(
            !fs::read_to_string(&manifest_path)
                .unwrap()
                .contains("process")
        );
        let project_text = format!("{PROJECT}process=\"desk\"\n");
        fs::write(&manifest_path, &project_text).unwrap();
        let project = Manifest::parse_str(&project_text).unwrap();
        let default = project.project.as_ref().unwrap().process.as_deref();
        let context = ChangeContext::for_node(&project, ".", None).unwrap();
        let directory = context.directory(&ChangeId::parse(ID).unwrap());
        let parse = |text: &str| ChangeManifest::parse_str(text, &context, &directory).unwrap();
        let with_process = |value: &str| format!("{CHANGE}\nprocess = {value}\n");
        let base = parse(CHANGE);
        let night_text = with_process("\"night\"");
        let night = parse(&night_text);
        assert_eq!(
            select(Some(&night), default, "native").unwrap(),
            ProcessSelection::Change("night".into())
        );
        assert_eq!(
            select(Some(&parse(&with_process("\"\""))), default, "native").unwrap(),
            ProcessSelection::Project("desk".into())
        );
        assert_eq!(
            select(Some(&base), Some(""), "native").unwrap(),
            ProcessSelection::BuiltIn("native".into())
        );
        assert_eq!(
            select(None, Some(" native "), "native").unwrap(),
            ProcessSelection::Project(" native ".into())
        );
        assert!(
            matches!(select(Some(&parse(&with_process("2"))), default, "native"), Err(ProcessError::Project { reason }) if reason == "syntax: metadata.process")
        );

        let inputs = [
            NormativeInput {
                path: "intent.md",
                bytes: b"Intent",
            },
            NormativeInput {
                path: "acceptance.md",
                bytes: b"Accept",
            },
        ];
        assert_eq!(
            base.intent_identity(&inputs).unwrap().digest(),
            night.intent_identity(&inputs).unwrap().digest()
        );

        let dir = root.path().join(directory);
        fs::create_dir_all(&dir).unwrap();
        let change_path = dir.join(CHANGE_MANIFEST);
        fs::write(&change_path, with_process("\"native\"")).unwrap();
        assert_eq!(
            process_status(root.path(), ID, false).unwrap().process,
            "native"
        );
        fs::write(&change_path, with_process("\"core\"")).unwrap();
        let err = process_status(root.path(), ID, false).unwrap_err();
        assert!(
            matches!(&err, ProcessError::Unknown { change, name, matches } if change == ID && name == "core" && matches.is_empty())
        );
        assert_eq!(
            err.to_string(),
            format!(
                "process-unknown: change {ID}, process core, matching flows [] (violates REQ spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-RESOLUTION ; fix: select a unique process for this change)"
            )
        );
    }
}
