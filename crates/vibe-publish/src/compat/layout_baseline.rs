//! Compare the staged package against the tree held for this publication attempt.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-PUBLISH-GATE");

use super::{CompatReport, Release, gate, inventory};
use crate::PublishError;
use crate::layout_publish::{LayoutTarget, PublishItem, TargetTree, read_target};
use anyhow::{Result, ensure};
use semver::Version;
use std::{fs, path::Path};

#[derive(Default)]
pub(crate) struct LayoutGate {
    policy: Option<(Release, bool)>,
    pub(crate) report: Option<CompatReport>,
}

impl LayoutGate {
    pub(crate) fn single(
        payload: &Path,
        item: &PublishItem,
        allow: bool,
    ) -> Result<Self, PublishError> {
        let invalid = |reason| PublishError::SourceInvalid {
            path: item.tree.clone(),
            reason,
        };
        let candidate = inventory(payload).map_err(|e| invalid(e.to_string()))?;
        if candidate.coordinate != format!("{}/{}", item.group, item.name)
            || candidate.version != item.version
        {
            return Err(invalid("staged package identity changed".into()));
        }
        Ok(Self {
            policy: Some((candidate, allow)),
            report: None,
        })
    }

    pub(crate) fn target(&self, target: &LayoutTarget) -> Result<TargetTree, PublishError> {
        read_target(target).map_err(|e| match (&self.policy, e) {
            (None, e) | (_, e @ PublishError::DirtyWorkingCopy { .. }) => e,
            _ => PublishError::AnchorBaselineUnavailable,
        })
    }

    pub(crate) fn check(&mut self, root: &Path) -> Result<(), PublishError> {
        if let Some((candidate, allow)) = &self.policy {
            let baseline =
                previous(root, candidate).map_err(|_| PublishError::AnchorBaselineUnavailable)?;
            self.report = gate(candidate, baseline.as_ref(), *allow)?;
        }
        Ok(())
    }
}

fn previous(root: &Path, candidate: &Release) -> Result<Option<Release>> {
    let mut parent = root.to_path_buf();
    // Prove the mount is readable before treating a missing coordinate as new.
    fs::read_dir(root)?.next().transpose()?;
    for component in candidate.coordinate.split('/') {
        parent.push(component);
        match fs::symlink_metadata(&parent) {
            Ok(m) => ensure!(m.is_dir(), "invalid coordinate directory"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        }
    }
    let mut best = None;
    for entry in fs::read_dir(&parent)? {
        let entry = entry?;
        if let Some(version) = entry
            .file_name()
            .to_str()
            .and_then(|s| s.strip_prefix('v'))
            .and_then(|v| Version::parse(v).ok())
            && version.cmp_precedence(&candidate.version).is_lt()
            && best.as_ref().is_none_or(|(v, _)| &version > v)
            && !entry.file_type()?.is_file()
        {
            best = Some((version, entry));
        }
    }
    best.map(|(version, entry)| {
        ensure!(
            entry.file_type()?.is_dir(),
            "invalid selected release directory"
        );
        let prior = inventory(&entry.path())?;
        ensure!(
            prior.version == version && prior.coordinate == candidate.coordinate,
            "release identity mismatch"
        );
        Ok(prior)
    })
    .transpose()
}
