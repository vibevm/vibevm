//! Requested original-host facts over a finite complete selected observation.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-HOST-INVENTORY",
    r = 1
);
use super::declared::{DeclaredDocumentObservation, observe_source_document};
use super::*;
use vibe_spec::source_policy::PackagePolicyObservation;

pub(super) fn observe(
    root: &Path,
    coordinate: &str,
    policy: &PackagePolicyObservation,
) -> Result<AuthoredSourceObservation, RegistryError> {
    let captured = policy.capture_host_inventory(coordinate)?;
    let documents = captured
        .resources()
        .iter()
        .map(|resource| SourceFileWitness::of(resource.relative(), resource.bytes()))
        .collect::<Vec<_>>();
    let rows = policy
        .source_rows()
        .ok_or_else(|| policy.unsupported("host facts without explicit source rows"))?;
    let doc_allowed = policy
        .package()
        .is_some_and(|package| package.kind == vibe_core::PackageKind::Doc);
    let mut facts = Vec::new();
    let mut units = Vec::new();
    let mut addresses = std::collections::BTreeSet::new();
    let mut native_documents = std::collections::BTreeSet::new();
    let mut issue = None;
    let mut parse_issues = Vec::new();
    for resource in captured.resources() {
        let observation = observe_source_document(
            coordinate,
            rows,
            doc_allowed,
            resource.relative(),
            Some(resource.bytes()),
        )
        .map_err(|_| policy.unsupported("host facts source selection changed"))?;
        match observation {
            DeclaredDocumentObservation::Facts {
                facts: found,
                units: found_units,
                ..
            } => {
                if !native_documents.insert(vibe_spec::canonical_doc_path(resource.relative())) {
                    issue.get_or_insert_with(|| {
                        format!(
                            "native source address is ambiguous: {}",
                            resource.relative()
                        )
                    });
                    continue;
                }
                for fact in found {
                    if !addresses.insert(fact.address.clone()) {
                        issue.get_or_insert_with(|| {
                            format!("duplicate native fact address: {}", fact.address)
                        });
                        break;
                    }
                    facts.push(fact);
                }
                units.extend(found_units);
            }
            DeclaredDocumentObservation::Invalid { reason, line, .. } => {
                parse_issues.push(SourceIssue {
                    path: root.join(resource.relative()),
                    line,
                    message: reason,
                });
            }
            DeclaredDocumentObservation::Raw { .. }
            | DeclaredDocumentObservation::OrdinaryMarkdown { .. }
            | DeclaredDocumentObservation::Unclassified { .. } => {}
            _ => {
                return Err(policy
                    .unsupported("host facts selected source has no supported native reader")
                    .into());
            }
        }
    }
    policy.recheck_host_inventory(&captured)?;
    assign_native_spaces(&mut units, |rel| is_plain_file(&root.join(rel)));
    units.sort_by(|a, b| a.address.cmp(&b.address));
    let mut parse_issues = parse_issues.into_iter();
    Ok(match issue {
        Some(message) => AuthoredSourceObservation::Invalid {
            documents,
            other_issues: parse_issues.collect(),
            browsing: vec![],
            issue: SourceIssue {
                path: root.into(),
                line: 0,
                message,
            },
        },
        None if parse_issues.len() > 0 => AuthoredSourceObservation::Invalid {
            documents,
            issue: parse_issues
                .next()
                .ok_or_else(|| policy.unsupported("missing parse diagnostic"))?,
            other_issues: parse_issues.collect(),
            browsing: units,
        },
        None => {
            facts.sort_by(|a, b| a.address.cmp(&b.address));
            AuthoredSourceObservation::Available {
                facts,
                documents,
                units,
                diagnostics: Vec::new(),
            }
        }
    })
}
