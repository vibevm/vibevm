specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#PROCESS-SELECTION");
use super::{ChangeManifest, ProcessError, project_error};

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
        assert_eq!(process_status(root.path(), ID).unwrap().process, "native");
        fs::write(&change_path, with_process("\"core\"")).unwrap();
        let err = process_status(root.path(), ID).unwrap_err();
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
