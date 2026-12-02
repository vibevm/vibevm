//! A package that uses dialect sources or unit attributes declares the vibe
//! release that reads them (PROP-081 #POLYGLOT-PACKAGES-DECLARE-MIN-VERSION).

specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-081#POLYGLOT-PACKAGES-DECLARE-MIN-VERSION"
);

use std::fs;
use std::path::{Path, PathBuf};

use specmark::spec;
use vibe_core::manifest::Manifest;

use crate::{CheckId, CheckReport, Finding, Severity};

const MESSAGE: &str = "this package uses dialect sources or unit attributes but declares no [compatibility] min_vibe_version; released vibe versions before the first polyglot release refuse it";
const FIX: &str =
    "set [compatibility] min_vibe_version to the first vibe release that reads these constructs";

/// Warn when the selected package uses a construct released vibe versions refuse
/// and declares no `min_vibe_version`.
#[spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-081#POLYGLOT-PACKAGES-DECLARE-MIN-VERSION"
)]
pub(super) fn check(project_root: &Path, manifest: &Manifest, report: &mut CheckReport) {
    if manifest.package.is_none() || manifest.compatibility.min_vibe_version.is_some() {
        return;
    }
    if vibe_core::manifest::dialect_rows(manifest).is_empty() && !has_unit_attributes(project_root)
    {
        return;
    }
    report.push(Finding {
        check: CheckId::ManifestValidity,
        severity: Severity::Warning,
        path: Some(PathBuf::from(Manifest::FILENAME)),
        line: None,
        column: None,
        field: Some("compatibility.min_vibe_version".to_string()),
        package: None,
        message: MESSAGE.to_string(),
        why: None,
        fix: Some(FIX.to_string()),
    });
}

/// Whether an XML spec document below the specs root (generated boot outputs
/// aside, links not followed) carries a kind, a key, a label or a relation.
/// A document that does not parse counts as carrying none.
fn has_unit_attributes(project_root: &Path) -> bool {
    walkdir::WalkDir::new(project_root.join(vibe_core::layout::current_specs_root()))
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| {
            entry.file_type().is_file()
                && entry
                    .path()
                    .extension()
                    .is_some_and(|extension| extension == "xml")
                && entry
                    .path()
                    .strip_prefix(project_root)
                    .is_ok_and(|relative| !vibe_core::layout::is_generated_boot_output(relative))
        })
        .any(|entry| {
            fs::read_to_string(entry.path())
                .ok()
                .and_then(|text| vibe_specdoc::from_xml(&text).ok())
                .is_some_and(|doc| vibe_specdoc::has_model_attributes(&doc))
        })
}
