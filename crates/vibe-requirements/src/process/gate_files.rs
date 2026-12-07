specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#GATE-KINDS");

use super::{ArtifactState, ArtifactStatus, FileScan, ProcessError, project_error};
use vibe_dialect::process::gates::{GateDef, GateEvidence, GateKind, GateObservation, observe};
use vibe_dialect::{FilePattern, Process};
use vibe_safefs::{Pinned, Project};

/// Collect only the evidence needed by a file gate, below the held change directory.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-088#GATE-KINDS")]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-088#GATES-ARE-READ-ONLY")]
pub(super) fn file_gate(
    project: &Project,
    dir: &Pinned,
    gate: &GateDef,
    artifacts: &[ArtifactStatus],
    process: &Process,
) -> Result<Option<GateObservation>, ProcessError> {
    let scan = FileScan::new(project, true);
    let files;
    let bytes;
    let spelling;
    let evidence = match &gate.kind {
        GateKind::NonEmptyArtifact { artifact } => {
            let def = process
                .artifacts
                .iter()
                .find(|a| a.id == *artifact)
                .ok_or_else(|| {
                    project_error(format!("missing definition for artifact {artifact}"))
                })?;
            let status = artifacts
                .iter()
                .find(|a| a.id == *artifact)
                .ok_or_else(|| project_error(format!("missing status for artifact {artifact}")))?;
            files = scan.matches(dir, &def.patterns)?;
            if files != status.files {
                return Err(project_error(format!(
                    "gate matches disagree with status for artifact {artifact}"
                )));
            }
            let first = if let Some(path) = files.first() {
                bytes = read_observed(project, dir, path)?;
                if files.len() == 1 && crate::change::scaffold::untouched(path, &bytes) {
                    let mut observation = observe(
                        &gate.id,
                        GateEvidence::Content {
                            artifact,
                            first: None,
                        },
                    );
                    observation.status = vibe_dialect::process::gates::GateStatus::Unsatisfied;
                    observation.detail = format!("untouched {path} scaffold");
                    return Ok(Some(observation));
                }
                Some((path.as_str(), bytes.as_slice()))
            } else {
                None
            };
            if (status.state == ArtifactState::Done) == files.is_empty() {
                return Err(project_error(format!(
                    "gate matches disagree with status for artifact {artifact}"
                )));
            }
            GateEvidence::Content { artifact, first }
        }
        GateKind::ReviewRecorded { pattern } => {
            files = scan.matches(dir, std::slice::from_ref(pattern))?;
            spelling = match pattern {
                FilePattern::Literal(path) => path.clone(),
                FilePattern::Tree {
                    directory,
                    extension,
                } => format!("{directory}/**/*.{extension}"),
            };
            GateEvidence::Review {
                pattern: &spelling,
                first: files.first().map(String::as_str),
            }
        }
        GateKind::NoOpenQuestions | GateKind::PinsFresh => return Ok(None),
    };
    Ok(Some(observe(&gate.id, evidence)))
}

pub(super) fn read_observed(
    project: &Project,
    dir: &Pinned,
    path: &str,
) -> Result<Vec<u8>, ProcessError> {
    project
        .read_source_bytes_in(dir, path)
        .map_err(project_error)?
        .ok_or_else(|| project_error(format!("observed gate file {path} disappeared")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io};

    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#GATE-KINDS")]
    fn gate_files_distinguish_absence_and_refusal_during_admission() {
        let root = tempfile::tempdir().unwrap();
        let project = Project::open(root.path()).unwrap();
        let dir = project.root_dir().unwrap();
        fs::write(root.path().join("required.md"), "contents").unwrap();
        let patterns = [FilePattern::Literal("required.md".into())];
        let mut scan = FileScan::new(&project, true);
        scan.classify = |_, name| {
            assert_eq!(name, "required.md");
            Err(project_error(io::Error::from(
                io::ErrorKind::PermissionDenied,
            )))
        };
        assert!(scan.matches(&dir, &patterns).is_err());
        let files = FileScan::new(&project, true)
            .matches(&dir, &patterns)
            .unwrap();
        fs::remove_file(root.path().join("required.md")).unwrap();
        assert!(read_observed(&project, &dir, &files[0]).is_err());
    }

    #[cfg(unix)]
    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#GATES-ARE-READ-ONLY")]
    fn gate_files_distinguish_absence_and_refusal_for_links() {
        use std::os::unix::fs::symlink;
        use vibe_dialect::Artifact;
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let path = root.path().join("accept");
        let leaf = path.join("a.md");
        let target = outside.path().join("a.md");
        fs::create_dir(&path).unwrap();
        fs::write(&leaf, "# Heading").unwrap();
        fs::write(&target, "outside").unwrap();
        let project = Project::open(root.path()).unwrap();
        let dir = project.root_dir().unwrap();
        let pattern = FilePattern::Tree {
            directory: "accept".into(),
            extension: "md".into(),
        };
        let process = Process {
            name: "desk".into(),
            artifacts: vec![Artifact {
                id: "accept".into(),
                patterns: vec![pattern.clone()],
                needs: vec![],
            }],
            gates: vec![],
        };
        let gate = GateDef {
            id: "content".into(),
            kind: GateKind::NonEmptyArtifact {
                artifact: "accept".into(),
            },
        };
        let review = GateDef {
            id: "review".into(),
            kind: GateKind::ReviewRecorded { pattern },
        };
        let run = |g| {
            let snapshot = super::super::artifacts(&project, &dir, &process, false).unwrap();
            file_gate(&project, &dir, g, &snapshot, &process)
        };
        symlink(&target, path.join("ignore.bin")).unwrap();
        assert_eq!(
            run(&gate).unwrap().unwrap().detail,
            "artifact accept: accept/a.md"
        );
        fs::rename(&leaf, path.join("original")).unwrap();
        symlink(&target, &leaf).unwrap();
        assert!(run(&gate).is_err());
        assert!(run(&review).is_err());
        let saved = root.path().join("saved");
        fs::rename(&path, &saved).unwrap();
        symlink(outside.path(), &path).unwrap();
        assert!(run(&gate).is_err());
        assert!(run(&review).is_err());
        assert_eq!(fs::read(saved.join("original")).unwrap(), b"# Heading");
        assert_eq!(fs::read(target).unwrap(), b"outside");
    }
}
