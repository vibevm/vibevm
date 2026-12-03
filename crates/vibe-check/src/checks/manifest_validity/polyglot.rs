//! A package that uses dialect sources or unit attributes declares the vibe
//! release that reads them (PROP-081 #POLYGLOT-PACKAGES-DECLARE-MIN-VERSION).

specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-081#POLYGLOT-PACKAGES-DECLARE-MIN-VERSION"
);

use std::path::{Path, PathBuf};

use specmark::spec;
use vibe_core::manifest::{Manifest, SelectedSource, SourceInterpretation, SourceSelector};
use vibe_spec::source_policy::{PackageSourceMode, observe_package_policy};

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

/// Select the reader before opening a file. Parse failures are not evidence.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-090#POLYGLOT-MIN-VERSION-MARKDOWN")]
fn has_unit_attributes(project_root: &Path) -> bool {
    let Ok(policy) = observe_package_policy(project_root) else {
        return false;
    };
    let Some(package) = policy.package() else {
        return false;
    };
    let carries = |path: &str, media: &str| {
        let parser = match media {
            "application/xml" => vibe_specdoc::from_xml,
            "text/markdown" => vibe_specdoc::from_markdown,
            _ => return false,
        };
        let Ok(Some(bytes)) = policy.read_source_bytes(path) else {
            return false;
        };
        std::str::from_utf8(&bytes)
            .ok()
            .and_then(|text| parser(text).ok())
            .is_some_and(|doc| vibe_specdoc::has_model_attributes(&doc))
    };
    let mode = policy.mode();
    let rows = policy.package_sources().unwrap_or_default();
    let root = match mode {
        PackageSourceMode::Legacy => project_root.join(vibe_core::layout::current_specs_root()),
        PackageSourceMode::Explicit => project_root.to_owned(),
        PackageSourceMode::ExplicitEmpty | PackageSourceMode::MissingManifest => return false,
    };
    let in_native_scope = |path: &Path| {
        rows.iter()
            .filter(|row| row.interpretation() == SourceInterpretation::VibeSpec)
            .any(|row| {
                let scope = row.selector();
                Path::new(scope.path()).starts_with(path)
                    || matches!(scope, SourceSelector::Directory(dir) if path.starts_with(dir))
            })
    };
    walkdir::WalkDir::new(root)
        .follow_root_links(false)
        .into_iter()
        .filter_entry(|entry| {
            mode == PackageSourceMode::Legacy
                || (entry.file_name() != ".git"
                    && entry
                        .path()
                        .strip_prefix(project_root)
                        .is_ok_and(in_native_scope))
        })
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .any(|entry| {
            let Ok(path) = entry.path().strip_prefix(project_root) else {
                return false;
            };
            if vibe_core::layout::is_generated_boot_output(path) {
                return false;
            }
            let Some(relative) = path.to_str() else {
                return false;
            };
            let relative = relative.replace(std::path::MAIN_SEPARATOR, "/");
            let media = if mode == PackageSourceMode::Legacy {
                match path.extension().and_then(|ext| ext.to_str()) {
                    Some("xml") => "application/xml",
                    Some("md") => "text/markdown",
                    _ => return false,
                }
            } else {
                let Ok(SelectedSource::Descriptor { descriptor, .. }) =
                    package.select_source(&relative)
                else {
                    return false;
                };
                if descriptor.interpretation() != SourceInterpretation::VibeSpec {
                    return false;
                }
                descriptor.media()
            };
            carries(&relative, media)
        })
}
