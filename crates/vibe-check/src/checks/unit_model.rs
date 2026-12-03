//! Structural rules and relation addresses in the project's native specs.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-MODEL-CHECK");

use std::path::{Path, PathBuf};

use specmark::{cell, spec};
use vibe_core::{
    layout,
    manifest::{SelectedSource, SourceInterpretation, in_mount_directory, select_source_rows},
};
use vibe_spec::{
    SpecAddress,
    source_policy::{PackageSourceMode, observe_package_policy},
};
use vibe_specdoc::doc::{SpecDoc, Vocabulary};
use walkdir::WalkDir;

use crate::{Check, CheckId, CheckOptions, CheckReport};

/// The [`CheckId::UnitModel`] cell.
#[cell(seam = "Check", variant = "unit-model")]
pub struct UnitModelCheck;

impl Check for UnitModelCheck {
    fn id(&self) -> CheckId {
        CheckId::UnitModel
    }

    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-MODEL-CHECK")]
    fn run(&self, project_root: &Path, _opts: &CheckOptions, report: &mut CheckReport) {
        for (path, doc) in documents(project_root) {
            for message in document_findings(&doc) {
                report.err(self.id(), Some(path.clone()), None, message);
            }
        }
    }
}

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-090#CHECK-UNIT-MODEL-PARITY")]
fn documents(project_root: &Path) -> Vec<(PathBuf, SpecDoc)> {
    let Ok(policy) = observe_package_policy(project_root) else {
        return Vec::new();
    };
    let mode = policy.mode();
    if mode == PackageSourceMode::ExplicitEmpty {
        return Vec::new();
    }
    let rows = policy.source_rows().unwrap_or_default();
    let mut docs: Vec<_> = WalkDir::new(project_root.join(layout::current_specs_root()))
        .follow_root_links(false)
        .into_iter()
        .filter_entry(|entry| {
            entry
                .path()
                .strip_prefix(project_root)
                .is_ok_and(|path| !in_mount_directory(rows, &vibe_core::machine_json_path(path)))
        })
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .filter_map(|entry| {
            let path = entry.path().strip_prefix(project_root).ok()?;
            if layout::is_generated_boot_output(path) {
                return None;
            }
            let relative = path.to_str()?.replace(std::path::MAIN_SEPARATOR, "/");
            let media = match mode {
                PackageSourceMode::Explicit => {
                    match select_source_rows("unit_model", rows, &relative).ok()? {
                        SelectedSource::Descriptor { descriptor, .. }
                            if descriptor.interpretation() == SourceInterpretation::VibeSpec =>
                        {
                            descriptor.media()
                        }
                        _ => return None,
                    }
                }
                PackageSourceMode::Legacy | PackageSourceMode::MissingManifest => {
                    match path.extension()?.to_str()? {
                        "xml" => "application/xml",
                        "md" => "text/markdown",
                        _ => return None,
                    }
                }
                PackageSourceMode::ExplicitEmpty => return None,
            };
            let bytes = policy.read_source_bytes(&relative).ok()??;
            let text = std::str::from_utf8(&bytes).ok()?;
            let doc = match media {
                "application/xml" => vibe_specdoc::from_xml_with(text, Vocabulary::Spec).ok()?,
                "text/markdown" => vibe_specdoc::from_markdown(text).ok()?,
                _ => return None,
            };
            Some((path.to_owned(), doc))
        })
        .collect();
    if policy.recheck_unchanged().is_err() {
        return Vec::new();
    }
    docs.sort_by(|a, b| a.0.cmp(&b.0));
    docs
}

fn document_findings(doc: &SpecDoc) -> Vec<String> {
    // The structural validator visits units in the same pre-order as this walk.
    let mut violations = vibe_specdoc::unit_rule_violations(doc)
        .into_iter()
        .peekable();
    let mut pending: Vec<_> = doc.sections.iter().rev().collect();
    let mut messages = Vec::new();
    while let Some(section) = pending.pop() {
        pending.extend(section.sections.iter().rev());
        let Some(id) = section.id.as_deref() else {
            continue;
        };
        while let Some(v) = violations.next_if(|v| v.section_id.as_deref() == Some(id)) {
            messages.push(v.message);
        }
        for relation in &section.relations {
            if !SpecAddress::parse(&relation.target).is_ok_and(|address| !address.anchor.is_empty())
            {
                messages.push(format!("unit `{id}` has a `{}` relation whose ref `{}` is not a spec:// address with an anchor", relation.verb.as_str(), relation.target));
            }
        }
    }
    messages
}

#[cfg(test)]
#[path = "unit_model/tests.rs"]
mod tests;
