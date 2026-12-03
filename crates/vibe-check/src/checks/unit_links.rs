//! The relations of the project's own units, resolved against the units of
//! the project and of every package its lock selects: `link-missing` is an
//! Error and `link-void` a Warning (PROP-081 table of codes, PROP-078
//! ##UNITS-REPORT-RELATION-STATE).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE");

use std::path::{Path, PathBuf};

use specmark::{cell, spec};
use vibe_core::manifest::{Manifest, SpecFormat};

use vibe_workspace::edge_warnings::EdgeWarningProvider;

use crate::{Check, CheckId, CheckOptions, CheckReport, Finding, Severity};

/// Append the provider's observed tombstone edges to an existing report.
///
/// ```
/// use vibe_check::{CheckReport, append_edge_warnings};
/// use vibe_workspace::edge_warnings::EdgeWarningProvider;
/// fn check(root: &std::path::Path, provider: &dyn EdgeWarningProvider) -> anyhow::Result<CheckReport> {
///     let mut report = CheckReport::default();
///     append_edge_warnings(root, provider, &mut report)?;
///     Ok(report)
/// }
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#VIBE-CHECK-SURFACES-CODE-EDGES")]
pub fn append_edge_warnings(
    root: &Path,
    provider: &dyn EdgeWarningProvider,
    report: &mut CheckReport,
) -> anyhow::Result<()> {
    for edge in provider.warnings(root)? {
        report.push(Finding {
            check: CheckId::UnitLinks,
            severity: Severity::Warning,
            path: Some(edge.file.into()),
            line: Some(usize::try_from(edge.line)?),
            column: None,
            field: None,
            package: None,
            message: format!(
                "code-edge-to-tombstone: {} targets {}",
                edge.symbol, edge.uri
            ),
            why: None,
            fix: edge
                .heir
                .map(|uri| format!("update the code edge to {uri}")),
        });
    }
    Ok(())
}

/// The [`CheckId::UnitLinks`] cell.
#[cell(seam = "Check", variant = "unit-links")]
#[spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIAGNOSTIC-CODES-ARE-A-CLOSED-LIST"
)]
pub struct UnitLinksCheck;

impl Check for UnitLinksCheck {
    fn id(&self) -> CheckId {
        CheckId::UnitLinks
    }

    fn run(&self, project_root: &Path, _opts: &CheckOptions, report: &mut CheckReport) {
        // A tree that is no workspace node, or a node without a group, has
        // no addressable unit; other cells report what is wrong with it.
        let Ok(selected) = vibe_workspace::Workspace::discover_selected(project_root) else {
            return;
        };
        let format = materialized_format(&selected.workspace.root_manifest);
        let Ok(links) = vibe_requirements::units::unit_links(&selected.selected_root, Some(format))
        else {
            return;
        };
        for link in links {
            if !parses(&link.target) {
                continue;
            }
            let path = Some(PathBuf::from(&link.document));
            let line = link.line.and_then(|line| usize::try_from(line).ok());
            match (link.state, &link.heir) {
                ("missing", _) => report.err(
                    CheckId::UnitLinks,
                    path,
                    line,
                    format!(
                        "link-missing: unit `{}` has a `{}` relation to `{}`, which resolves to no unit and no fact",
                        link.unit, link.verb, link.target
                    ),
                ),
                ("void", Some(heir)) => report.warn(
                    CheckId::UnitLinks,
                    path,
                    line,
                    format!(
                        "link-void: unit `{}` has a `{}` relation to `{}`, which is a tombstone; its heir is `{}`",
                        link.unit, link.verb, link.target, heir
                    ),
                ),
                ("void", None) => report.warn(
                    CheckId::UnitLinks,
                    path,
                    line,
                    format!(
                        "link-void: unit `{}` has a `{}` relation to `{}`, which is a tombstone without an heir",
                        link.unit, link.verb, link.target
                    ),
                ),
                _ => {}
            }
        }
    }
}

/// Whether a target is a `spec://` address with an anchor; one that is not
/// is reported once, by `unit_model` (PROP-078 ##CHECK-RELATION-REF-PARSES).
fn parses(target: &str) -> bool {
    vibe_spec::SpecAddress::parse(target).is_ok_and(|address| !address.anchor.is_empty())
}

/// The installed representation `vibe install` used, by the rule of
/// `vibe_orchestrator::resolve_spec_format`: the project's `spec_format`,
/// else `[install].spec_format` of the user config, else the default.
fn materialized_format(manifest: &Manifest) -> SpecFormat {
    manifest
        .consumer_node()
        .and_then(|node| node.spec_format)
        .or_else(|| {
            vibe_core::user_config::UserConfig::load()
                .ok()
                .and_then(|config| config.install.spec_format)
        })
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "unit_links/tests.rs"]
mod tests;
