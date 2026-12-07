//! Facts from the existing installed binding; witnesses name observed output bytes.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-QUERY-READ",
    r = 1
);
use super::*;
use specmark::spec;
use vibe_core::manifest::SourceInterpretation;
use vibe_spec::{FileResolver, ResolveError};

/// Observe the selected installed inventory. Logical source paths determine
/// addresses and witness labels; witness hashes describe materialized bytes,
/// never an inferred original-file digest. Record/read failures remain errors;
/// invalid native syntax retains the complete captured document witnesses.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-QUERY-READ-LAW")]
pub fn observe_installed_source(
    resolver: &FileResolver,
    group: &str,
    name: &str,
) -> Result<AuthoredSourceObservation, ResolveError> {
    let binding = resolver.installed_source_binding(group, name)?;
    let expected = binding.expectation();
    let mut rows = binding
        .outputs()
        .iter()
        .filter(|row| row.interpretation.is_some())
        .collect::<Vec<_>>();
    rows.sort_by(|a, b| a.source_path.cmp(&b.source_path));
    let mut captured = Vec::new();
    for row in rows {
        let bytes = resolver.read_installed_source(
            expected.group.as_str(),
            &expected.name,
            &row.source_path,
            None,
        )?;
        captured.push((row, bytes));
    }
    let mut documents = captured
        .iter()
        .map(|(row, bytes)| SourceFileWitness::of(&row.source_path, bytes))
        .collect::<Vec<_>>();
    let coordinate = format!("{}/{}", expected.group, expected.name);
    let mut facts = Vec::new();
    let mut units = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let mut issue = None;
    let mut parse_issues = Vec::new();
    for (row, bytes) in &captured {
        let Some(interpretation @ (SourceInterpretation::VibeSpec | SourceInterpretation::VibeDoc)) =
            row.interpretation
        else {
            continue;
        };
        let vocabulary = if interpretation == SourceInterpretation::VibeDoc {
            vibe_specdoc::doc::Vocabulary::Doc
        } else {
            vibe_specdoc::doc::Vocabulary::Spec
        };
        let parsed = std::str::from_utf8(bytes)
            .map_err(|error| {
                (
                    1 + bytes[..error.valid_up_to()]
                        .iter()
                        .filter(|&&b| b == 10)
                        .count(),
                    error.to_string(),
                )
            })
            .and_then(|text| {
                super::declared::parse_native_document(text, &row.media, vocabulary)
                    .map_err(|error| (error.line, error.message))
            });
        let parsed = parsed.and_then(|doc| {
            address_prefix(&coordinate, &row.source_path)
                .map(|prefix| {
                    (
                        authored_facts(&doc, &prefix),
                        collect_units(&doc, &prefix, &row.source_path),
                    )
                })
                .map_err(|error| (0, error.to_string()))
        });
        match parsed {
            Ok((rows, found_units)) => {
                units.extend(found_units);
                for fact in rows {
                    if !seen.insert(fact.address.clone()) {
                        issue = Some(SourceIssue {
                            path: row.source_path.clone().into(),
                            line: 0,
                            message: format!("duplicate full fact address `{}`", fact.address),
                        });
                        break;
                    }
                    facts.push(fact);
                }
            }
            Err((line, message)) => parse_issues.push(SourceIssue {
                path: row.source_path.clone().into(),
                line,
                message,
            }),
        }
        if issue.is_some() {
            break;
        }
    }
    assign_native_spaces(&mut units, |rel| binding.output_for_source(rel).is_some());
    let mut trees = Vec::new();
    for (_, source) in binding
        .manifest()
        .into_iter()
        .flat_map(vibe_core::manifest::dialect_rows)
    {
        let relative = super::dialect::slot_tree_path(source);
        let bytes = if binding.output_for_source(&relative).is_some() {
            let bytes = resolver.read_installed_source(
                expected.group.as_str(),
                &expected.name,
                &relative,
                None,
            )?;
            documents.push(SourceFileWitness::of(relative, &bytes));
            Some(bytes)
        } else {
            None
        };
        trees.push((source, bytes));
    }
    let mut diagnostics = Vec::new();
    super::dialect::apply_slot_trees(&coordinate, trees, &mut units, &mut diagnostics).map_err(
        |error| ResolveError::SourceObservation {
            path: coordinate.clone(),
            reason: error.to_string(),
        },
    )?;
    documents.sort_by(|a, b| a.path.cmp(&b.path));
    resolver.recheck_installed_package(expected.group.as_str(), &expected.name)?;
    Ok(match issue {
        Some(issue) => AuthoredSourceObservation::Invalid {
            documents,
            issue,
            other_issues: vec![],
            browsing: vec![],
        },
        None if !parse_issues.is_empty() => {
            let mut errors = parse_issues.into_iter();
            let issue = errors
                .next()
                .ok_or_else(|| ResolveError::SourceObservation {
                    path: coordinate.clone(),
                    reason: "missing parse diagnostic".into(),
                })?;
            AuthoredSourceObservation::Invalid {
                documents,
                issue,
                other_issues: errors.collect(),
                browsing: units,
            }
        }
        None => {
            facts.sort_by(|a, b| a.address.cmp(&b.address));
            units.sort_by(|a, b| a.address.cmp(&b.address));
            AuthoredSourceObservation::Available {
                facts,
                documents,
                units,
                diagnostics,
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_bound_source_refuses_instead_of_falling_back_to_suffix_scan() {
        let root = tempfile::tempdir().unwrap();
        let resolver = FileResolver::new(
            root.path(),
            vibe_spec::SelfCoordinate::new(Some("org.host".into()), "host".into()),
        );
        assert!(observe_installed_source(&resolver, "org.example", "package").is_err());
    }
}
