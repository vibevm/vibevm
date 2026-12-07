//! Held exact-file source observations for the incumbent facts API.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-OBSERVATION-LAW");
use super::declared::{
    CapturedDeclaredDocument, DeclaredDocumentObservation, exact_declared_files,
    observe_declared_source,
};
use super::*;
use vibe_spec::source_policy::PackagePolicyObservation;

pub(super) fn observe(
    root: &Path,
    coordinate: &str,
    source_kind: SourceKind,
    policy: &PackagePolicyObservation,
) -> Result<AuthoredSourceObservation, RegistryError> {
    if matches!(source_kind, SourceKind::Host) {
        return super::host::observe(root, coordinate, policy);
    }
    let package = policy
        .package()
        .ok_or_else(|| policy.unsupported("declared facts without package context"))?;
    if format!("{}/{}", package.group, package.name) != coordinate {
        return Err(RegistryError::InvalidCoordinate {
            coordinate: coordinate.into(),
            reason: "source manifest differs from the selected coordinate".into(),
        });
    }
    let paths =
        exact_declared_files(package).map_err(|_| policy.unsupported("facts directory census"))?;
    let mut held = Vec::new();
    for path in paths {
        let bytes = policy.read_source_bytes(&path)?;
        held.push((path, bytes));
    }
    let documents = held
        .iter()
        .filter_map(|(path, bytes)| bytes.as_deref().map(|b| SourceFileWitness::of(path, b)))
        .collect();
    let inputs: Vec<_> = held
        .iter()
        .map(|(path, bytes)| CapturedDeclaredDocument {
            path,
            bytes: bytes.as_deref(),
        })
        .collect();
    let observed = observe_declared_source(package, &inputs);
    policy.recheck_unchanged()?;
    let invalid = |documents, message| AuthoredSourceObservation::Invalid {
        documents,
        other_issues: vec![],
        browsing: vec![],
        issue: SourceIssue {
            path: root.into(),
            line: 0,
            message,
        },
    };
    match observed {
        Err(error) => Ok(invalid(
            documents,
            format!("declared source refused: {error:?}"),
        )),
        Ok(value) if value.complete => {
            let mut units = value.units;
            assign_native_spaces(&mut units, |rel| is_plain_file(&root.join(rel)));
            Ok(AuthoredSourceObservation::Available {
                facts: value.facts,
                documents,
                units,
                diagnostics: Vec::new(),
            })
        }
        Ok(value) => {
            let mut problems = value.documents.iter().filter_map(|(path, row)| match row {
                DeclaredDocumentObservation::Invalid { reason, line, .. } => Some(SourceIssue {
                    path: root.join(path),
                    line: *line,
                    message: reason.clone(),
                }),
                _ => None,
            });
            if let Some(issue) = problems.next() {
                let other_issues = problems.collect();
                let mut browsing = value.units;
                assign_native_spaces(&mut browsing, |rel| is_plain_file(&root.join(rel)));
                return Ok(AuthoredSourceObservation::Invalid {
                    documents,
                    issue,
                    other_issues,
                    browsing,
                });
            }
            let issue = value
                .documents
                .iter()
                .find(|(_, row)| {
                    !matches!(
                        row,
                        DeclaredDocumentObservation::Facts { .. }
                            | DeclaredDocumentObservation::Raw { .. }
                            | DeclaredDocumentObservation::OrdinaryMarkdown { .. }
                            | DeclaredDocumentObservation::Unclassified { .. }
                    )
                })
                .map(|(path, row)| {
                    format!(
                        "declared source {path} is incomplete: {}",
                        match row {
                            DeclaredDocumentObservation::NeedsInput { .. } =>
                                "ambiguous interpretation needs input",
                            DeclaredDocumentObservation::Unavailable { .. } => "source unavailable",
                            DeclaredDocumentObservation::Invalid { .. } =>
                                "selected syntax invalid",
                            _ => "unsupported reader",
                        }
                    )
                })
                .unwrap_or_else(|| "declared source census is incomplete".into());
            Ok(invalid(documents, issue))
        }
    }
}
