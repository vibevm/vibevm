specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-FILE");

use std::collections::BTreeSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::PackageMeta;
use crate::manifest::{declarant_path, declarant_path_component};
use crate::package_ref::PackageKind;

/// A flow package's `[[process]]` declaration names a file without selecting it.
///
/// ```
/// use vibe_core::manifest::ProcessDecl;
///
/// let desk = ProcessDecl { name: "desk".into(), path: "process/desk.toml".into() };
/// assert_eq!(desk.name, "desk");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProcessDecl {
    /// Portable name identifying the process in this package.
    pub name: String,
    /// Process file path relative to the declaring package root.
    pub path: String,
}

/// Whether a process name is a portable component of 1–64 lowercase ASCII letters,
/// digits or hyphens.
///
/// ```
/// use vibe_core::manifest::process_name_is_valid;
/// assert!(process_name_is_valid("desk-2"));
/// assert!(!process_name_is_valid("con"));
/// ```
#[must_use]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-FILE"
)]
pub fn process_name_is_valid(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && declarant_path_component(name).is_ok()
}

pub(super) fn validate_processes(
    package: Option<&PackageMeta>,
    rows: &[ProcessDecl],
) -> Result<(), String> {
    if rows.is_empty() {
        return Ok(());
    }
    if !package.is_some_and(|p| p.kind == PackageKind::Flow) {
        return Err("invalid process declaration: package.kind".into());
    }
    let mut names = BTreeSet::new();
    for row in rows {
        if !process_name_is_valid(&row.name) || !names.insert(&row.name) {
            return Err("invalid process declaration: process.name".into());
        }
        if row
            .path
            .split('/')
            .any(|part| matches!(part, "" | "." | ".."))
            || declarant_path(Path::new(&row.path)).is_err()
        {
            return Err("invalid process declaration: process.path".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::Manifest;

    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-FILE")]
    fn flow_process_manifest_roundtrips_closed_rows() {
        let fixture = r#"[package]
group="org.demo"
name="starter"
kind="flow"
version="1.0.0"
[[process]]
name="desk"
path="process/desk.toml"
"#;
        let manifest = Manifest::parse_str(fixture).unwrap();
        let encoded = toml::to_string(&manifest).unwrap();
        let reparsed = Manifest::parse_str(&encoded).unwrap();
        assert_eq!(
            reparsed.processes,
            [ProcessDecl {
                name: "desk".into(),
                path: "process/desk.toml".into()
            }]
        );
        assert!(reparsed.project.is_none());

        for (invalid, diagnostic) in [
            (
                format!("{fixture}[[process]]\nname='desk'\npath='other.toml'"),
                "invalid process declaration: process.name",
            ),
            (
                fixture.replace("\"desk\"", "\"con\""),
                "invalid process declaration: process.name",
            ),
            (
                fixture.replace("flow", "tool"),
                "invalid process declaration: package.kind",
            ),
            (format!("{fixture}extra=true"), "unknown field"),
        ] {
            let error = Manifest::parse_str(&invalid).unwrap_err().to_string();
            assert!(error.contains(diagnostic), "{error}");
        }
        for path in ["../desk.toml", "a//b", "C:desk", "a/./b", "a/"] {
            let invalid = fixture.replace("process/desk.toml", path);
            let error = Manifest::parse_str(&invalid).unwrap_err().to_string();
            assert!(
                error.contains("invalid process declaration: process.path"),
                "{error}"
            );
        }

        let mut edited = reparsed;
        edited.processes[0].name = "con".into();
        assert!(
            toml::to_string(&edited)
                .unwrap_err()
                .to_string()
                .contains("invalid process declaration: process.name")
        );
        edited.processes.clear();
        assert!(!toml::to_string(&edited).unwrap().contains("process"));
    }
}
