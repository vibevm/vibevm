specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-FILE");

use super::{Manifest, PackageMeta, ProjectSection};

impl Manifest {
    /// A bare consumer-project manifest — `[project]` only.
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-FILE"
    )]
    pub fn new_project(name: impl Into<String>, version: impl Into<String>) -> Self {
        Manifest {
            project: Some(ProjectSection {
                name: name.into(),
                group: None,
                kind: None,
                version: version.into(),
                epoch: None,
                process: None,
                process_mode: None,
                spec_format: None,
                sources: None,
                authors: Vec::new(),
                license: None,
                description: None,
                title: None,
                homepage: None,
                keywords: Vec::new(),
                format: None,
                materialization: crate::manifest::Materialization::default(),
            }),
            ..Manifest::default()
        }
    }

    /// A bare publishable-package manifest — `[package]` only.
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-FILE"
    )]
    pub fn new_package(meta: PackageMeta) -> Self {
        Manifest {
            package: Some(meta),
            ..Manifest::default()
        }
    }

    /// `true` iff this node is a publishable package.
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-FILE"
    )]
    pub fn is_package(&self) -> bool {
        self.package.is_some()
    }

    /// `true` iff this node coordinates a workspace.
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-FILE"
    )]
    pub fn is_workspace_root(&self) -> bool {
        self.workspace.is_some()
    }
}
