specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#REPO-PROVIDER-PACKAGES");

use super::{Error, Manifest, Result};
use crate::PackageKind;
use crate::manifest::{PackageProviderDecl, ProviderTransportDecl};
use std::collections::BTreeSet;

fn invalid(reason: &str) -> Error {
    Error::InvalidManifest {
        reason: reason.to_owned(),
    }
}
fn protected(group: &str) -> bool {
    group == "org.vibevm" || group.starts_with("org.vibevm.")
}

impl Manifest {
    pub(in crate::manifest::document) fn validate_repo_and_provider(&self) -> Result<()> {
        let kind = self.package.as_ref().map(|p| p.kind);
        if kind == Some(PackageKind::Repo) {
            if self.repository.is_empty() {
                return Err(invalid("repo package needs at least one [[repository]]"));
            }
            let allowed = Manifest {
                package: self.package.clone(),
                compatibility: self.compatibility.clone(),
                repository: self.repository.clone(),
                ..Default::default()
            };
            if self != &allowed {
                return Err(invalid(
                    "repo packages permit only [package], [compatibility], and [[repository]]",
                ));
            }
            let mut aliases = BTreeSet::new();
            for decl in &self.repository {
                decl.validate().map_err(invalid)?;
                if !aliases.insert(&decl.alias) {
                    return Err(invalid("duplicate repository.alias"));
                }
            }
        } else if !self.repository.is_empty() {
            return Err(invalid("[[repository]] requires kind=repo"));
        }
        let mut ids = BTreeSet::new();
        for decl in &self.package_provider {
            let pkg = self
                .package
                .as_ref()
                .filter(|p| p.kind == PackageKind::App && self.application.is_some())
                .ok_or_else(|| {
                    invalid("[[package_provider]] requires kind=app with [application]")
                })?;
            if !PackageProviderDecl::valid_id(&decl.id) || !ids.insert(&decl.id) {
                return Err(invalid(
                    "invalid, reserved, or duplicate package_provider.id",
                ));
            }
            if protected(decl.namespace_group.as_str()) && !protected(pkg.group.as_str()) {
                return Err(invalid("reserved package_provider.namespace_group"));
            }
            if decl.protocol != "vibe-pkg-provider/1" {
                return Err(invalid("unsupported package_provider.protocol"));
            }
            if let ProviderTransportDecl::Cli { launcher } = &decl.transport
                && (self.installer_options.is_empty()
                    || !self.installer_options.iter().all(|o| {
                        o.launchers
                            .iter()
                            .any(|l| &l.id == launcher && l.effective_kind().terminal())
                    }))
            {
                return Err(invalid(
                    "package_provider.transport.launcher must name a non-GUI launcher in every installer option",
                ));
            }
        }
        Ok(())
    }
}
