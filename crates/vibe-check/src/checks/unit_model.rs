//! Structural rules and relation addresses in the project's XML specs.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-MODEL-CHECK");

use std::fs;
use std::path::{Path, PathBuf};

use specmark::{cell, spec};
use vibe_spec::SpecAddress;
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

fn documents(project_root: &Path) -> Vec<(PathBuf, SpecDoc)> {
    let root = project_root.join(vibe_core::layout::current_specs_root());
    let generated = project_root.join(vibe_core::layout::current_boot_static_xml());
    let mut docs: Vec<_> = WalkDir::new(root)
        .follow_root_links(false)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .filter_map(|entry| {
            let path = entry.path();
            if path == generated || path.extension()?.to_str()? != "xml" {
                return None;
            }
            let text = fs::read_to_string(path).ok()?;
            let doc = vibe_specdoc::from_xml_with(&text, Vocabulary::Spec).ok()?;
            Some((path.strip_prefix(project_root).ok()?.to_owned(), doc))
        })
        .collect();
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
