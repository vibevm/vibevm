//! Revalidate the bounded census, then check each original immediately before
//! its individual publication. There is no set-wide commit or rollback.
use super::{
    CHANGED, Coordinate, Effect, RenamePackageArgs,
    census::{self, FileEdit, RenamePlan},
};
use anyhow::{Context, Result, bail};
use std::path::Path;
use vibe_safefs::{Project, PublishError, PublishStage, Published};
use vibe_workspace::Workspace;

const STALE: &str = "rename-package refused: preview revision is stale; preview again";

pub(super) fn execute(
    args: &RenamePackageArgs,
    plan: &RenamePlan,
    effect: &mut Effect,
    complete: &mut bool,
) -> Result<()> {
    effect.pending = plan.edits.iter().map(|e| e.path.clone()).collect();
    *complete = true;
    if args
        .expect_revision
        .as_ref()
        .is_some_and(|rev| rev != &plan.revision)
    {
        bail!(STALE);
    }
    let mut project = Project::open(&plan.root)?;
    project.preflight_set(&effect.pending)?;
    *complete = false;
    let current = Workspace::discover(&args.path)
        .with_context(|| format!("{CHANGED}: `{}`", args.path.display()))?;
    if current.root != plan.root {
        bail!("{CHANGED}: `{}`", current.root.display());
    }
    let fresh = census::plan_pinned(
        &project,
        &current,
        &Coordinate::parse(&args.old)?,
        &Coordinate::parse(&args.new)?,
    )
    .context(CHANGED)?;
    *complete = true;
    if fresh.revision != plan.revision {
        if args.expect_revision.is_some() {
            bail!(STALE);
        }
        if let Some(path) = plan
            .inputs
            .keys()
            .chain(fresh.inputs.keys())
            .find(|p| plan.inputs.get(*p) != fresh.inputs.get(*p))
        {
            bail!("{CHANGED}: `{path}`");
        }
        plan.specs.revalidate(&current)?;
        bail!(CHANGED);
    }
    if !args.dry_run {
        publish_all(&mut project, &plan.root, &plan.edits, effect)?;
    }
    Ok(())
}

trait Writer {
    fn read_original(&mut self, path: &str) -> Result<Option<Vec<u8>>>;
    fn publish(&mut self, path: &str, bytes: &[u8]) -> Result<Published, PublishError>;
}
impl Writer for Project {
    fn read_original(&mut self, path: &str) -> Result<Option<Vec<u8>>> {
        self.read_file(path)
    }
    fn publish(&mut self, path: &str, bytes: &[u8]) -> Result<Published, PublishError> {
        self.write_atomic(path, bytes)
    }
}

fn publish_all(
    writer: &mut impl Writer,
    root: &Path,
    edits: &[FileEdit],
    effect: &mut Effect,
) -> Result<()> {
    for (i, edit) in edits.iter().enumerate() {
        if writer
            .read_original(&edit.path)
            .with_context(|| format!("{CHANGED}: `{}`", edit.path))?
            .as_deref()
            != Some(edit.original.as_bytes())
        {
            bail!("{CHANGED}: `{}`", edit.path);
        }
        match writer.publish(&edit.path, edit.rewritten.as_bytes()) {
            Ok(p) => {
                effect.directories(root, p.created_directories);
                effect.written.push(edit.path.clone());
            }
            Err(e) => {
                effect.directories(root, e.created_directories);
                let uncertain = matches!(e.stage, PublishStage::PossiblyPublished);
                if uncertain {
                    effect.uncertain.push(edit.path.clone());
                }
                effect.pending = edits[i + usize::from(uncertain)..]
                    .iter()
                    .map(|e| e.path.clone())
                    .collect();
                return Err(e
                    .source
                    .context(format!("publishing `{}`: {:?}", edit.path, e.stage)));
            }
        }
        effect.pending.remove(0);
    }
    effect.state = "complete";
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::refactor::rename_package::census::EditKind;
    use std::{collections::BTreeMap, path::PathBuf};

    #[derive(Copy, Clone)]
    enum Fault {
        LateEdit,
        Before,
        Possibly(bool),
    }
    struct Fake {
        files: BTreeMap<String, Vec<u8>>,
        calls: Vec<String>,
        fault: Fault,
    }
    impl Writer for Fake {
        fn read_original(&mut self, path: &str) -> Result<Option<Vec<u8>>> {
            if path == "b"
                && matches!(self.fault, Fault::LateEdit)
                && self.calls.as_slice() == ["a"]
            {
                self.files
                    .insert(path.into(), b"# concurrent\noriginal".to_vec());
            }
            Ok(self.files.get(path).cloned())
        }
        fn publish(&mut self, path: &str, bytes: &[u8]) -> Result<Published, PublishError> {
            self.calls.push(path.into());
            if path == "a" {
                self.files.insert(path.into(), bytes.into());
                return Ok(Published {
                    created_directories: vec![],
                });
            }
            let stage = match self.fault {
                Fault::LateEdit => panic!("must not overwrite a competing edit"),
                Fault::Before => PublishStage::BeforePublication,
                Fault::Possibly(ours) => {
                    self.files.insert(
                        path.into(),
                        if ours {
                            bytes.into()
                        } else {
                            b"other editor".to_vec()
                        },
                    );
                    PublishStage::PossiblyPublished
                }
            };
            Err(PublishError {
                stage,
                created_directories: vec![PathBuf::from("created")],
                source: anyhow::anyhow!("original diagnostic"),
            })
        }
    }
    #[test]
    fn late_edit_and_publication_failures_are_classified() {
        let edits = ["a", "b"].map(|p| FileEdit {
            kind: EditKind::Manifest,
            path: p.into(),
            original: "original".into(),
            rewritten: "renamed".into(),
            occurrences: 1,
        });
        for fault in [
            Fault::LateEdit,
            Fault::Before,
            Fault::Possibly(false),
            Fault::Possibly(true),
        ] {
            let mut writer = Fake {
                calls: vec![],
                fault,
                files: ["a", "b", "generated", "untouched"]
                    .map(|p| (p.into(), b"original".to_vec()))
                    .into(),
            };
            let mut effect = Effect::new();
            effect.pending = edits.iter().map(|e| e.path.clone()).collect();
            let err = publish_all(&mut writer, Path::new("."), &edits, &mut effect).unwrap_err();
            effect.failed(&err);
            assert_eq!(effect.written, ["a"]);
            assert_eq!(writer.files["a"], b"renamed");
            assert_eq!(writer.files["generated"], b"original");
            assert_eq!(writer.files["untouched"], b"original");
            assert_eq!(
                effect.next_action,
                Some(
                    "inspect reported paths and resolve publication state; then preview again before applying"
                )
            );
            if matches!(fault, Fault::Possibly(_)) {
                assert_eq!(effect.state, "unknown");
                assert!(effect.pending.is_empty());
                assert_eq!(effect.uncertain, ["b"]);
            } else {
                assert_eq!(effect.state, "partial");
                assert_eq!(effect.pending, ["b"]);
                assert!(effect.uncertain.is_empty());
            }
            let expected: &[u8] = match fault {
                Fault::LateEdit => b"# concurrent\noriginal",
                Fault::Before => b"original",
                Fault::Possibly(true) => b"renamed",
                Fault::Possibly(false) => b"other editor",
            };
            assert_eq!(writer.files["b"], expected);
            if matches!(fault, Fault::LateEdit) {
                assert_eq!(writer.calls, ["a"]);
                assert!(effect.error.unwrap().contains(CHANGED));
            } else {
                assert_eq!(writer.calls, ["a", "b"]);
                assert!(effect.created_directories.contains("created"));
                assert!(effect.error.unwrap().contains("original diagnostic"));
            }
        }
    }
}
