//! Membership of the selected node's authored boot files in its generated INDEX.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-HOST-BOOT");

use std::{collections::BTreeSet, fs, io, path::Path};

use anyhow::{Context, Result};
use specmark::cell;
use vibe_core::{layout, machine_json_path, manifest::Manifest};
use vibe_spec::source_policy::{PackageSourceMode, observe_package_policy};
use vibe_workspace::Workspace;

use crate::{Check, CheckId, CheckOptions, CheckReport};

/// Require an exact INDEX path for each eligible authored boot resource.
#[cell(seam = "Check", variant = "boot-index-missing-entry")]
pub struct BootIndexMissingEntryCheck;

impl Check for BootIndexMissingEntryCheck {
    fn id(&self) -> CheckId {
        CheckId::BootIndexMissingEntry
    }

    fn run(&self, root: &Path, _: &CheckOptions, report: &mut CheckReport) {
        if let Err(error) = inspect(root, report) {
            report.err(
                self.id(),
                Some(Manifest::FILENAME.into()),
                None,
                format!("cannot determine authored boot membership: {error:#}"),
            );
        }
    }
}

fn inspect(root: &Path, report: &mut CheckReport) -> Result<()> {
    let policy = observe_package_policy(root)?;
    let captured = match policy.mode() {
        PackageSourceMode::Explicit => Some(policy.capture_authored_boot()?),
        PackageSourceMode::Legacy => None,
        PackageSourceMode::ExplicitEmpty | PackageSourceMode::MissingManifest => {
            policy.recheck_unchanged()?;
            return Ok(());
        }
    };
    let expected: BTreeSet<String> = match &captured {
        Some(boot) => boot
            .resources()
            .iter()
            .map(|r| r.relative().to_owned())
            .collect(),
        None => legacy_paths(root)?,
    };
    let recheck = || match &captured {
        Some(boot) => policy.recheck_authored_boot(boot),
        None => policy.recheck_unchanged(),
    };
    if expected.is_empty() {
        recheck()?;
        return Ok(());
    }
    let node = Workspace::discover_selected(root)?.selected;
    let index = layout::current_boot_index();
    let indexed = indexed_paths(&root.join(&index));
    recheck()?;
    let id = CheckId::BootIndexMissingEntry;
    match indexed {
        Err(error) => report.err(
            id,
            Some(index),
            None,
            format!("cannot read required boot INDEX: {error:#}"),
        ),
        Ok(indexed) => {
            for path in expected {
                let path = if node.as_str() == "." {
                    path
                } else {
                    format!("{}/{path}", node.as_str())
                };
                if !indexed.contains(&path) {
                    report.err(
                        id,
                        Some(path.clone().into()),
                        None,
                        format!("authored boot path `{path}` is missing from INDEX"),
                    );
                }
            }
        }
    }
    Ok(())
}

fn legacy_paths(root: &Path) -> Result<BTreeSet<String>> {
    let dir = layout::current_boot_dir();
    let mut paths = BTreeSet::new();
    let entries = match fs::read_dir(root.join(&dir)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(paths),
        result => result.context("listing authored boot directory")?,
    };
    for entry in entries {
        let entry = entry?;
        let path = dir.join(entry.file_name());
        if entry.file_type()?.is_file()
            && vibe_specdoc::is_spec_source(&path)
            && !layout::is_generated_boot_output(&path)
            && !layout::is_reserved_boot_authored_input(&path)
        {
            paths.insert(machine_json_path(&path));
        }
    }
    Ok(paths)
}

fn indexed_paths(index: &Path) -> Result<BTreeSet<String>> {
    let text = fs::read_to_string(index)?;
    let document: toml::Table = toml::from_str(&text)?;
    let Some(rows) = document.get("entry") else {
        return Ok(BTreeSet::new());
    };
    rows.as_array()
        .context("expected [[entry]] tables")?
        .iter()
        .enumerate()
        .map(|(i, row)| {
            row.get("path")
                .and_then(toml::Value::as_str)
                .map(str::to_owned)
                .with_context(|| format!("expected a string at entry[{i}].path"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{opts, write_minimal_project};

    #[test]
    fn required_index_errors_name_the_index_not_an_invented_path() {
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        write_minimal_project(root);
        let rel = layout::current_boot_index();
        let index = root.join(&rel);
        fs::remove_file(&index).unwrap();
        for text in [
            None,
            Some("["),
            Some("[[entry]]\npath = 1"),
            Some("entry = 'wrong'"),
        ] {
            if let Some(text) = text {
                fs::write(&index, text).unwrap();
            }
            let mut report = CheckReport::default();
            BootIndexMissingEntryCheck.run(root, &opts(), &mut report);
            assert_eq!(report.count(crate::Severity::Error), 1);
            assert_eq!(report.findings[0].path.as_ref(), Some(&rel));
            assert!(report.findings[0].message.contains("INDEX:"));
        }
    }

    #[test]
    fn empty_policy_ignores_excluded_bytes_and_other_origins() {
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        write_minimal_project(root);
        fs::write(
            root.join("vibe.toml"),
            "[project]\nname='empty'\nversion='1.0.0'\nsources=[]\n",
        )
        .unwrap();
        fs::write(
            root.join(layout::current_boot_dir()).join("excluded.xml"),
            [0xff],
        )
        .unwrap();
        fs::write(
            root.join(layout::current_boot_index()),
            "[[entry]]\npath='elsewhere/only.md'\n",
        )
        .unwrap();
        let mut report = CheckReport::default();
        BootIndexMissingEntryCheck.run(root, &opts(), &mut report);
        assert!(report.findings.is_empty(), "{:?}", report.findings);
    }
}
