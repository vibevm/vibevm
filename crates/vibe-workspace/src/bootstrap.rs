specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#BOOTSTRAP-MANIFEST");

use anyhow::{Context, Result, ensure};
use serde::Serialize;
use vibe_safefs::Project;

use crate::{SelectedWorkspace, installed_flows::installed_flows};

mod apply;
#[cfg(test)]
mod apply_cases;
pub use apply::{BootstrapCollisionResidual, apply};
mod preflight;
use preflight::{Identities, Target};

/// The ordered result of checking one installed flow against a selected project.
#[derive(Debug, Serialize)]
pub struct BootstrapReport {
    /// Report format identifier.
    pub protocol: &'static str,
    /// Installed flow coordinate (`group/name`).
    pub package: String,
    /// Overall result, e.g. `planned` for a successful preview.
    pub outcome: &'static str,
    /// One row for every declared file, in manifest order.
    pub files: Vec<BootstrapRow>,
    /// Refusal reason, omitted for a successful preview.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<&'static str>,
}

/// One copy requested by the flow, with its observed target state.
#[derive(Debug, Serialize)]
pub struct BootstrapRow {
    /// Source path relative to the installed flow.
    pub source: String,
    /// Target path relative to the selected project.
    pub target: String,
    /// `create` when absent; `exists` when occupied.
    pub state: &'static str,
}

struct Prepared {
    _project: Project,
    _copies: Vec<(Target, Vec<u8>)>,
    report: BootstrapReport,
}

/// Check a flow's source files and target paths without creating files or directories.
/// Existing regular files are reported as collisions rather than overwritten.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND"
)]
pub fn preview(selected: &SelectedWorkspace, package: &str) -> Result<BootstrapReport> {
    Ok(prepare(selected, package, false)?.report)
}

fn prepare(selected: &SelectedWorkspace, package: &str, apply: bool) -> Result<Prepared> {
    let workspace = Project::open(&selected.workspace.root)?;
    let mut matching = installed_flows(&workspace)?
        .into_iter()
        .filter(|flow| flow.coordinate == package);
    let unavailable = || format!("flow bootstrap unavailable: {package}");
    let flow = matching.next().with_context(unavailable)?;
    ensure!(matching.next().is_none(), unavailable());
    let decl = flow.manifest.bootstrap.with_context(unavailable)?;
    let project = Project::open(&selected.selected_root)?;
    let mut ids = Identities::default();
    let mut files = Vec::with_capacity(decl.files.len());
    let mut copies = Vec::with_capacity(decl.files.len());
    for file in decl.files {
        let bytes = workspace
            .read_source_bytes_in(&flow.root, &file.source)?
            .with_context(|| format!("bootstrap source missing: {}", file.source))?;
        let target = ids.target(&project, &file.target, apply)?;
        files.push(BootstrapRow {
            source: file.source,
            target: file.target,
            state: if target.exists { "exists" } else { "create" },
        });
        copies.push((target, bytes));
    }
    Ok(Prepared {
        _project: project,
        _copies: copies,
        report: BootstrapReport {
            protocol: "vibe-flow-bootstrap/1",
            package: flow.coordinate,
            outcome: "planned",
            files,
            code: None,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Workspace, vibedeps::slot_rel_path};
    use std::{fs, path::PathBuf};
    use vibe_core::{Group, manifest::Lockfile};

    const PACKAGE: &str = "org.demo/starter";
    pub(super) const STARTER: &str = r#"[package]
group="org.demo"
name="starter"
version="1.0.0"
kind="flow"
[[process]]
name="desk"
path="desk.toml"
"#;
    const BOOTSTRAP: &str = r#"[bootstrap]
files=[{source="s",target="new/a"},{source="s",target="keep"},{source="t",target="other"}]
"#;

    pub(super) fn fixture(root: &std::path::Path) -> Result<(SelectedWorkspace, PathBuf)> {
        let member = root.join("member");
        fs::create_dir(&member)?;
        fs::write(root.join("vibe.toml"), "[workspace]\nmembers=['member']\n")?;
        fs::write(
            member.join("vibe.toml"),
            "[project]\nname='member'\nversion='1.0.0'\n",
        )?;
        let selected = Workspace::discover_selected(&member)?;
        let slot = root.join(slot_rel_path(
            &Group::parse("org.demo")?,
            "starter",
            &semver::Version::new(1, 0, 0),
        ));
        fs::create_dir_all(&slot)?;
        fs::write(slot.join("vibe.toml"), format!("{STARTER}{BOOTSTRAP}"))?;
        let mut lock = Lockfile::empty("fixture", "1970-01-01T00:00:00Z");
        lock.packages.push(toml::from_str(
            r#"
kind="flow"
name="starter"
group="org.demo"
version="1.0.0"
source_url="file:///fixture"
content_hash="sha256:aa"
files_written=[]
"#,
        )?);
        lock.write(root.join(Lockfile::FILENAME))?;
        fs::write(slot.join("s"), b"one")?;
        fs::write(slot.join("t"), b"two")?;
        fs::write(member.join("keep"), b"old")?;
        fs::write(member.join("other"), b"older")?;
        Ok((selected, slot))
    }

    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-REPORT")]
    fn bootstrap_preflight_lists_all_rows_without_writes() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let (selected, slot) = fixture(tmp.path())?;
        let root = &selected.selected_root;
        let new = root.join("new");
        let keep = root.join("keep");
        let other = root.join("other");
        let report = preview(&selected, PACKAGE)?;
        assert_eq!(report.protocol, "vibe-flow-bootstrap/1");
        assert_eq!(report.package, PACKAGE);
        assert_eq!(report.outcome, "planned");
        assert_eq!(report.code, None);
        assert!(
            !serde_json::to_value(&report)?
                .as_object()
                .unwrap()
                .contains_key("code")
        );
        assert_eq!(
            report
                .files
                .iter()
                .map(|f| (f.source.as_str(), f.target.as_str(), f.state))
                .collect::<Vec<_>>(),
            [
                ("s", "new/a", "create"),
                ("s", "keep", "exists"),
                ("t", "other", "exists")
            ]
        );
        assert!(!new.exists());
        assert_eq!(fs::read(&keep)?, b"old");
        assert_eq!(fs::read(&other)?, b"older");

        fs::remove_file(&other)?;
        fs::hard_link(&keep, &other)?;
        for apply in [false, true] {
            let error = prepare(&selected, PACKAGE, apply).err().unwrap();
            assert!(
                error.to_string().contains("aliases another file"),
                "{error}"
            );
            assert!(!new.exists());
            assert_eq!(fs::read(&keep)?, b"old");
            assert_eq!(fs::read(&other)?, b"old");
        }
        fs::remove_file(&other)?;
        fs::write(&other, b"older")?;
        let mut ids = Identities::default();
        let held = Project::open(root)?.root_dir()?;
        ids.admit_parent(&held, "a")?;
        ids.admit_parent(&held, "a")?;
        assert!(ids.admit_parent(&held, "b").is_err());
        assert!(!new.exists());

        fs::remove_file(slot.join("t"))?;
        assert_eq!(
            preview(&selected, PACKAGE).unwrap_err().to_string(),
            "bootstrap source missing: t"
        );
        assert!(!new.exists());
        fs::write(slot.join("t"), b"two")?;
        fs::write(&new, b"not a directory")?;
        assert!(preview(&selected, PACKAGE).is_err());
        assert_eq!(fs::read(&new)?, b"not a directory");
        fs::remove_file(&new)?;
        fs::create_dir(root.join("NEW"))?;
        assert!(preview(&selected, PACKAGE).is_err());
        assert!(!root.join("NEW/a").exists());
        fs::remove_dir(root.join("NEW"))?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            symlink("absent", &new)?;
            assert!(prepare(&selected, PACKAGE, true).is_err());
            assert!(!root.join("absent").exists());
            fs::remove_file(&new)?;
            fs::remove_file(&keep)?;
            symlink("absent", &keep)?;
            assert!(preview(&selected, PACKAGE).is_err());
            let prepared = prepare(&selected, PACKAGE, true)?;
            assert_eq!(prepared.report.files[1].state, "exists");
            assert!(fs::symlink_metadata(&keep)?.is_symlink());
            assert!(!new.exists());
        }
        assert_eq!(fs::read(&other)?, b"older");
        fs::write(slot.join("vibe.toml"), STARTER)?;
        for pkg in [PACKAGE, "org.demo/missing"] {
            assert_eq!(
                preview(&selected, pkg).unwrap_err().to_string(),
                format!("flow bootstrap unavailable: {pkg}")
            );
        }
        Ok(())
    }
}
