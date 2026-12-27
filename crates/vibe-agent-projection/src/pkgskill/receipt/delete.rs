#![deny(unsafe_code)]
//! One rollback boundary across project and user loaders. Stage only owned leaves;
//! never rename a whole skill tree containing files outside the receipt.
use super::{
    nofollow::{LOCK_FILE, Project},
    state::*,
};
use crate::pkgskill::{PackageSkillReport, read_standalone_receipt, standalone_receipt_path};
use anyhow::{Context, Result, ensure};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
use vibe_safefs::EntryProof;

#[derive(Default)]
struct Removal {
    files: BTreeMap<PathBuf, String>,
    dirs: BTreeSet<PathBuf>,
}

impl Removal {
    fn add(&mut self, target: &Path, relative: &str, expected: String) -> Result<()> {
        let file = target.join(relative);
        vibe_safefs::ensure_no_follow_walk(target, &file, false)?;
        for dir in file
            .ancestors()
            .skip(1)
            .take_while(|d| d.starts_with(target))
        {
            self.dirs.insert(dir.to_owned());
        }
        self.insert(file, expected)
    }

    fn insert(&mut self, path: PathBuf, expected: String) -> Result<()> {
        ensure!(
            self.files
                .insert(path.clone(), expected.clone())
                .is_none_or(|old| old == expected),
            "conflicting ownership at {}",
            path.display()
        );
        Ok(())
    }

    fn execute(self, publish: impl FnOnce() -> Result<()>) -> Result<()> {
        let mut journal = Vec::new();
        let result = (|| {
            for (file, expected) in &self.files {
                let staged = Staged::move_file(file, expected)
                    .with_context(|| format!("staging skill removal at {}", file.display()))?;
                journal.push(staged);
                journal.last().unwrap().verify(expected)?;
            }
            publish()
        })();
        if let Err(error) = result {
            let mut failed = Vec::new();
            for staged in journal.iter().rev() {
                if let Err(e) = staged.restore() {
                    failed.push(format!("{}: {e:#}", staged.backup.display()));
                }
            }
            ensure!(
                failed.is_empty(),
                "{error:#}; rollback incomplete: {}",
                failed.join(", ")
            );
            return Err(error);
        }
        // Receipt publication is the commit point. Never roll back after a
        // backup has been retired, nor recursively delete unknown occupants.
        for staged in journal {
            staged
                .retire()
                .context("removal committed; cleaning staged skill file")?;
        }
        for dir in self.dirs.iter().rev() {
            let (parent, name) = parent_and_name(dir)?;
            parent.remove_dir_if_empty(&parent.root_dir()?, name)?;
        }
        Ok(())
    }
}

fn parent_and_name(path: &Path) -> Result<(Project, &str)> {
    let parent = Project::open(path.parent().context("missing skill parent")?)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .context("invalid skill filename")?;
    Ok((parent, name))
}

struct Staged {
    original: PathBuf,
    backup: PathBuf,
    proof: EntryProof,
}

impl Staged {
    fn move_file(path: &Path, expected: &str) -> Result<Self> {
        let (parent, name) = parent_and_name(path)?;
        let dir = parent.root_dir()?;
        let (proof, _) = parent
            .inspect_file_in(&dir, name)?
            .context("missing skill file")?;
        let bytes = parent
            .read_file_in(&dir, name)?
            .context("missing skill file")?;
        ensure!(digest(&bytes) == expected, "tampered skill file");
        let slot = dir.join(&format!(".vibe-delete-{}", fresh_nonce()));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&slot)?;
        let backup = slot.join(name);
        if let Err(error) = fs::rename(path, &backup) {
            let _ = fs::remove_dir(&slot);
            return Err(error.into());
        }
        Ok(Self {
            original: path.into(),
            backup,
            proof,
        })
    }

    fn verify(&self, expected: &str) -> Result<()> {
        let (stage, name) = parent_and_name(&self.backup)?;
        let dir = stage.root_dir()?;
        ensure!(
            stage
                .inspect_file_in(&dir, name)?
                .is_some_and(|(proof, _)| proof == self.proof),
            "skill file changed during staging"
        );
        ensure!(
            digest(
                &stage
                    .read_file_in(&dir, name)?
                    .context("missing staged file")?
            ) == expected,
            "skill bytes changed during staging"
        );
        Ok(())
    }

    fn restore(&self) -> Result<()> {
        // A concurrent replacement must never be overwritten by rollback.
        parent_and_name(&self.original)?;
        parent_and_name(&self.backup)?;
        fs::hard_link(&self.backup, &self.original)?;
        fs::remove_file(&self.backup)?;
        fs::remove_dir(self.backup.parent().unwrap())?;
        Ok(())
    }

    fn retire(&self) -> Result<()> {
        let (project, name) = parent_and_name(&self.backup)?;
        project.remove_file_proved_in(&project.root_dir()?, name, &self.proof)?;
        fs::remove_dir(self.backup.parent().unwrap())?;
        Ok(())
    }
}

pub(crate) fn remove_batch(
    root: &Path,
    paths: &BTreeMap<String, PathBuf>,
    preview: impl FnOnce() -> Result<Vec<PackageSkillReport>>,
) -> Result<Vec<PackageSkillReport>> {
    let project = Project::open(root)?;
    let _lock = project.lock(LOCK_FILE)?;
    let mut reports = preview()?;
    let mut receipt = read_receipt(&project)?.unwrap_or_else(empty_receipt);
    ensure!(
        receipt.applying.is_none(),
        "recover pending package-skill transaction before uninstall"
    );
    let mut removal = Removal::default();
    let mut changed = false;
    for report in &mut reports {
        if report.status != "would-remove" {
            continue;
        }
        report.status = "removed";
        let path = report.path.as_deref().context("missing uninstall path")?;
        let target = paths.get(path).context("unvalidated placement")?;
        if report.scope == "project" {
            if let Some(row) = receipt.binding.iter_mut().find(|row| {
                row.skill == report.skill
                    && row
                        .target
                        .iter()
                        .any(|t| t.path == path && t.agents.contains(&report.agent))
            }) {
                let group = row.target.iter_mut().find(|t| t.path == path).unwrap();
                group.agents.retain(|a| a != &report.agent);
                row.activation.remove(&report.agent);
                changed = true;
                if group.agents.is_empty() {
                    for file in &group.file {
                        removal.add(target, &file.path, file.sha256.clone())?;
                    }
                    row.target.retain(|t| !t.agents.is_empty());
                }
                continue;
            }
        }
        let loader = target.parent().context("missing loader root")?;
        let record = standalone_receipt_path(loader, &report.skill);
        let prior = read_standalone_receipt(&record, &report.skill)?
            .context("missing skill ownership receipt")?;
        let record_digest = digest(&fs::read(&record)?);
        for file in prior.file {
            if target.join(&file.path).try_exists()? {
                removal.add(target, &file.path, format!("sha256:{}", file.sha256))?;
            }
        }
        removal.insert(record, record_digest)?;
    }
    removal.execute(|| {
        if changed {
            write_receipt(&project, &receipt)?;
        }
        Ok(())
    })?;
    Ok(reports)
}

#[test]
fn later_tamper_restores_earlier_owned_file_and_keeps_neighbors() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = fs::canonicalize(dir.path())?;
    let mut removal = Removal::default();
    for name in ["a", "b"] {
        fs::write(root.join(name), name)?;
        removal.add(&root, name, digest(name.as_bytes()))?;
    }
    fs::write(root.join("mine"), "unrelated")?;
    fs::write(root.join("b"), "changed")?;
    assert!(removal.execute(|| panic!("must not publish")).is_err());
    assert_eq!(fs::read(root.join("a"))?, b"a");
    assert_eq!(fs::read(root.join("b"))?, b"changed");
    assert_eq!(fs::read(root.join("mine"))?, b"unrelated");
    assert_eq!(fs::read_dir(root)?.count(), 3);
    Ok(())
}
