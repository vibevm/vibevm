#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-091#FOLD-LANDING");
use super::{FoldPlan, OperationOutcome, PayloadUnit, evaluation::section_ids};
use std::{collections::BTreeSet, path::PathBuf};
use vibe_dialect::{Diagnostic, Severity};

pub type LandingMap = Vec<LandingEntry>;
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LandingEntry {
    pub item: String,
    pub operation: Option<String>,
    pub address: Option<String>,
}

fn anchor(text: &str) -> &str {
    text.split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '-' | '_'))
        .next()
        .unwrap_or_default()
}

pub(super) fn extract(text: &str, items: &mut BTreeSet<String>) {
    for rest in text.split("spec://").skip(1) {
        let token = rest.split_whitespace().next().unwrap_or_default();
        if let Some((path, fragment)) = token.split_once('#') {
            let id = anchor(fragment);
            if !id.is_empty() && !path.is_empty() {
                items.insert(format!("spec://{path}#{id}"));
            }
        }
    }
    for line in text.lines() {
        let Some(heading) = line.trim_start().strip_prefix('#') else {
            continue;
        };
        let heading = heading.trim_start_matches('#').trim_start();
        let Some((kind, body)) = heading.split_once([' ', ':']) else {
            continue;
        };
        if !matches!(
            kind.to_ascii_lowercase().as_str(),
            "requirement" | "req" | "scenario"
        ) {
            continue;
        }
        if let Some((_, rest)) = body
            .split_once("{#")
            .or_else(|| body.trim().strip_prefix('#').map(|s| ("", s)))
        {
            let id = anchor(rest);
            if !id.is_empty() {
                items.insert(format!("#{id}"));
            }
        }
    }
}

pub(super) fn declarations(
    manifest: &vibe_core::manifest::change::ChangeManifest,
    inputs: &[(PathBuf, Vec<u8>)],
) -> BTreeSet<String> {
    let mut items = BTreeSet::new();
    let origins: BTreeSet<_> = manifest
        .origins()
        .iter()
        .flat_map(|origin| {
            origin
                .documents
                .iter()
                .map(|doc| format!("Origin: {} ({})", doc.address, origin.package))
        })
        .collect();
    for (path, bytes) in inputs {
        let intent = path.ends_with("intent.md");
        for line in String::from_utf8_lossy(bytes).lines() {
            if !intent || !origins.contains(line) {
                extract(line, &mut items);
            }
        }
    }
    items
}

pub(super) fn operation(
    map: &mut LandingMap,
    payload: &[PayloadUnit],
    id: &str,
    target: &str,
    destination: Option<&str>,
) {
    let mut add = |item: String, address: Option<String>| {
        map.push(LandingEntry {
            item,
            operation: Some(id.to_owned()),
            address,
        })
    };
    add(target.to_owned(), destination.map(str::to_owned));
    if let Some(unit) = payload.iter().find(|p| p.operation == id) {
        let mut ids = BTreeSet::new();
        section_ids(&unit.section, &mut ids);
        let base = target.split('#').next().unwrap_or(target);
        for child in ids {
            let item = format!("{base}#{child}");
            if item != target {
                add(item.clone(), destination.map(|_| item));
            }
        }
    }
}

pub(super) fn reconcile(map: &mut LandingMap, items: &BTreeSet<String>) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    let mut extra = Vec::new();
    for item in items {
        let matches = |s: &str| s == item || (item.starts_with('#') && s.ends_with(item));
        let mut candidates = map
            .iter()
            .filter(|row| matches(&row.item) || row.address.as_deref().is_some_and(matches));
        let first = candidates.next().filter(|_| candidates.next().is_none());
        let address = first.and_then(|row| row.address.clone());
        if address.is_none() {
            diagnostics.push(Diagnostic {
                severity: Severity::Error,
                code: "unlanded-item",
                message: format!("unlanded normative item {item}: no unique landing operation"),
                address: Some(item.clone()),
                file: None,
                start_line: None,
                end_line: None,
                fix: Some("reconcile the declaration with the fold operations".into()),
            });
        }
        if first.is_none_or(|row| row.item != *item) {
            extra.push(LandingEntry {
                item: item.clone(),
                operation: first.and_then(|row| row.operation.clone()),
                address,
            });
        }
    }
    map.extend(extra);
    diagnostics
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-091#FOLD-LANDING")]
pub(super) fn populate(plan: &mut FoldPlan, payload: &[PayloadUnit], items: &BTreeSet<String>) {
    for row in &plan.operations {
        let address = (row.outcome != OperationOutcome::Refused)
            .then_some(row.renamed_to.as_deref().unwrap_or(&row.target));
        operation(
            &mut plan.landing_map,
            payload,
            &row.id,
            &row.target,
            address,
        );
    }
    plan.diagnostics
        .extend(reconcile(&mut plan.landing_map, items));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn declarations_are_exact_and_deduplicated() {
        let mut items = BTreeSet::new();
        extract(
            "[x](spec://g/p/d#A). `spec://g/p/d#A`\n## Requirement {#A}\n### Scenario #B\n## Scenario: descriptive title",
            &mut items,
        );
        assert_eq!(
            items,
            BTreeSet::from(["#A".into(), "#B".into(), "spec://g/p/d#A".into()])
        );
    }
    #[test]
    fn ambiguous_short_ids_and_refused_targets_have_no_landing() {
        let mut map = Vec::new();
        for target in ["spec://g/p/d#A", "spec://g/p/e#A"] {
            operation(&mut map, &[], target, target, Some(target));
        }
        operation(&mut map, &[], "op", "spec://g/p/d#B", None);
        let diagnostics = reconcile(
            &mut map,
            &BTreeSet::from([
                "#A".into(),
                "spec://g/p/d#B".into(),
                "spec://g/p/f#A".into(),
            ]),
        );
        assert_eq!(diagnostics.len(), 3);
        assert!(map[2..].iter().all(|row| row.address.is_none()));
    }
}
