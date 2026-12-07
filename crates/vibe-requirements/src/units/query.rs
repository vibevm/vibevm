//! The units query's grammar (PROP-078 ##UNITS-QUERY-SURFACES): what a caller may ask, refused before anything is read.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-QUERY-SURFACES");

use super::{
    UNITS_REPORT_PROTOCOL, UnitEntry, UnitKind, UnitOrigin, UnitRelation, UnitSource, UnitSpace,
    UnitsObservation, UnitsQueryEcho, UnitsReport,
};
use crate::QueryError;
use crate::{digest, sources};
use specmark::spec;
use std::path::PathBuf;
use vibe_wire::generated::requirements_report::SourceResultState;

/// Smallest accepted result limit.
pub const UNITS_LIMIT_MIN: u32 = 1;
/// Largest accepted result limit.
pub const UNITS_LIMIT_MAX: u32 = 256;

/// Validated filters and result limit for a units query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitsQuery {
    address_prefix: Option<String>,
    kind: Option<UnitKind>,
    space: Option<UnitSpace>,
    key: Option<String>,
    limit: u32,
}

impl Default for UnitsQuery {
    fn default() -> Self {
        Self {
            address_prefix: None,
            kind: None,
            space: None,
            key: None,
            limit: 100,
        }
    }
}

impl UnitsQuery {
    /// Validate wire spellings without reading sources or changing the key text.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-QUERY-SURFACES")]
    pub fn try_new(
        address_prefix: Option<&str>,
        kind: Option<&str>,
        space: Option<&str>,
        key: Option<&str>,
        limit: u32,
    ) -> Result<Self, UnitsQueryError> {
        if let Some(prefix) = address_prefix
            && !prefix.starts_with("spec://")
        {
            return Err(UnitsQueryError::InvalidQuery {
                member: "address_prefix",
                value: prefix.into(),
                reason: "an address prefix starts with spec://",
                fix: "pass a prefix such as spec://org.example/demo/common/",
            });
        }
        let kind = kind
            .map(|s| {
                UnitKind::parse(s).ok_or_else(|| UnitsQueryError::InvalidQuery {
                    member: "kind",
                    value: s.into(),
                    reason: "the kinds are req, scenario, principle, prop, design, guide",
                    fix: "pass one of the six kind spellings",
                })
            })
            .transpose()?;
        let space = space
            .map(|s| {
                UnitSpace::parse(s).ok_or_else(|| UnitsQueryError::InvalidQuery {
                    member: "space",
                    value: s.into(),
                    reason: "the spaces are baseline, change, closed",
                    fix: "pass one of the three space spellings",
                })
            })
            .transpose()?;
        if !(UNITS_LIMIT_MIN..=UNITS_LIMIT_MAX).contains(&limit) {
            return Err(UnitsQueryError::InvalidQuery {
                member: "limit",
                value: limit.to_string(),
                reason: "the limit is 1 to 256",
                fix: "pass a limit from 1 to 256",
            });
        }
        Ok(Self {
            address_prefix: address_prefix.map(str::to_owned),
            kind,
            space,
            key: key.map(str::to_owned),
            limit,
        })
    }

    pub fn address_prefix(&self) -> Option<&str> {
        self.address_prefix.as_deref()
    }
    pub fn kind(&self) -> Option<UnitKind> {
        self.kind
    }
    pub fn space(&self) -> Option<UnitSpace> {
        self.space
    }
    pub fn key(&self) -> Option<&str> {
        self.key.as_deref()
    }
    pub fn limit(&self) -> u32 {
        self.limit
    }
}

/// Inputs supplied by the caller for one units observation.
#[derive(Debug, Clone)]
pub struct UnitsContext {
    pub selected_root: PathBuf,
    pub observed_at: crate::Timestamp,
    pub materialized_format: Option<vibe_core::manifest::SpecFormat>,
}

impl UnitsQuery {
    pub(crate) fn echo(&self) -> UnitsQueryEcho {
        UnitsQueryEcho {
            address_prefix: self.address_prefix.clone(),
            kind: self.kind.map(|k| k.as_str().into()),
            space: self.space.map(|s| s.as_str().into()),
            key: self.key.clone(),
            limit: self.limit,
        }
    }
    fn admits(&self, entry: &UnitEntry, kind: UnitKind, space: UnitSpace) -> bool {
        self.address_prefix()
            .is_none_or(|p| entry.address.starts_with(p))
            && self.kind.is_none_or(|k| k == kind)
            && self.space.is_none_or(|s| s == space)
            && self.key().is_none_or(|k| entry.key.as_deref() == Some(k))
    }
}

/// Observe all selected sources before filtering, so relation targets outside
/// the returned page still resolve and filtering never changes the scope digest.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-SOURCES")]
pub fn units_query(
    query: &UnitsQuery,
    context: &UnitsContext,
) -> Result<UnitsReport, UnitsQueryError> {
    let selected = vibe_workspace::Workspace::discover_selected(&context.selected_root)
        .map_err(|source| QueryError::Workspace { source })?;
    let (outcomes, source_digest) = observe_units(&selected, context)?;
    project_page(query, context, outcomes, source_digest)
}

fn observe_units(
    selected: &vibe_workspace::SelectedWorkspace,
    context: &UnitsContext,
) -> Result<(Vec<sources::SourceOutcome>, String), UnitsQueryError> {
    let snapshot = vibe_facts::Registry::load_with_witnesses(&selected.selected_root)
        .map_err(|source| QueryError::Registry { source })?;
    let root = &selected.workspace.root;
    let coords = sources::enumerate(root, selected, &snapshot.registry)?;
    let mut outcomes = Vec::with_capacity(coords.len());
    let mut digests = Vec::new();
    for c in &coords {
        let outcome = if c.root.is_some() {
            sources::observe(c, root, &coords, context.materialized_format)?
        } else {
            sources::orphan_or_unavailable(c, &snapshot.registry)?
        };
        if let Some(d) = &outcome.result.digest {
            digests.push((c.kind.clone(), c.package.clone(), d.clone()));
        }
        outcomes.push(outcome);
    }
    Ok((
        outcomes,
        digest::scope_digest(selected.selected.as_str(), &digests, &snapshot.witnesses),
    ))
}

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR")]
pub(crate) fn expected_prefix(
    selected: &vibe_workspace::SelectedWorkspace,
    prefix: &str,
    context: &UnitsContext,
) -> Result<
    (
        std::collections::BTreeSet<String>,
        crate::change::evaluation::EvaluationWitness,
    ),
    UnitsQueryError,
> {
    let bracket = crate::change::evaluation::ReadBracket::begin(&selected.workspace.root, selected);
    let (outcomes, _) = observe_units(selected, context)?;
    let witness = bracket.finish(|tree| {
        // Recipe 1 commits to the complete sorted list of paths and raw byte digests.
        // Only the standalone legacy host inventory can be reconstructed here.
        let [host] = outcomes.as_slice() else {
            return None;
        };
        let manifest = &selected.workspace.root_manifest;
        if manifest
            .project
            .as_ref()
            .is_none_or(|p| p.sources.is_some())
            || tree.entry("vibe.lock").ok()?.is_some()
            || host.result.state != SourceResultState::Available
        {
            return None;
        }
        use vibe_core::{layout, machine_json_path};
        let specs = machine_json_path(&layout::current_specs_root());
        // Match the live host scanner: authored files in boot/ still count.
        let generated = [
            layout::current_boot_index(),
            layout::current_boot_static_md(),
            layout::current_boot_static_xml(),
        ]
        .map(|path| machine_json_path(&path));
        let mut files = Vec::new();
        for (path, _) in tree.entries_under(&specs).ok()? {
            if !generated.iter().any(|artifact| artifact == path)
                && vibe_specdoc::is_spec_source(std::path::Path::new(path))
            {
                files.push(vibe_facts::SourceFileWitness::of(
                    path,
                    &tree.bytes(path).ok()??,
                ));
            }
        }
        Some(
            host.result.digest.as_deref()
                == Some(&digest::source_result_digest(
                    &host.result.source.kind,
                    &host.result.source.package,
                    &files,
                )),
        )
    });
    let expected = outcomes
        .into_iter()
        .flat_map(|o| o.units)
        .filter(|u| {
            u.space == UnitSpace::Baseline
                && u.kind == Some(UnitKind::Req)
                && u.tombstone.is_none()
                && u.address.starts_with(prefix)
        })
        .map(|u| u.address)
        .collect();
    Ok((expected, witness))
}

fn project_page(
    query: &UnitsQuery,
    context: &UnitsContext,
    outcomes: Vec<sources::SourceOutcome>,
    source_digest: String,
) -> Result<UnitsReport, UnitsQueryError> {
    let index = super::links::LinkIndex::from_outcomes(&outcomes);
    let mut units = Vec::new();
    let mut diagnostics = Vec::new();
    for o in &outcomes {
        let source = &o.result.source;
        if o.result.state != SourceResultState::Available && o.diagnostics.is_empty() {
            let state = digest::source_state_spelling(&o.result.state);
            let reason = o
                .result
                .reason_code
                .as_ref()
                .map(|code| format!(" ({code})"))
                .unwrap_or_default();
            diagnostics.push(vibe_dialect::Diagnostic {
                severity: vibe_dialect::Severity::Warning,
                code: vibe_dialect::diagnostic::SOURCE_UNAVAILABLE,
                message: format!(
                    "source `{}` is {state}{reason}; it contributes no units",
                    source.package
                ),
                file: None,
                start_line: None,
                end_line: None,
                address: None,
                fix: None,
            });
            continue;
        }
        diagnostics.extend_from_slice(&o.diagnostics);
        for unit in o.units.iter().chain(&o.browsing) {
            let Some(kind) = unit.kind else { continue };
            let entry = UnitEntry {
                address: unit.address.clone(),
                kind: kind.as_str().into(),
                key: unit.key.clone(),
                label: unit.label.clone(),
                parent: unit.parent.clone(),
                space: unit.space.as_str().into(),
                digest: unit.digest.clone(),
                source: UnitSource {
                    kind: digest::kind_spelling(&source.kind).into(),
                    package: source.package.clone(),
                },
                origin: unit.origin.as_ref().map(|origin| UnitOrigin {
                    dialect: origin.dialect.clone(),
                    edition: origin.edition.clone(),
                    file: origin.file.clone(),
                    start_line: origin.start_line,
                    end_line: origin.end_line,
                }),
                relations: unit
                    .relations
                    .iter()
                    .map(|r| {
                        let (state, heir) = index.state(&r.target);
                        UnitRelation {
                            verb: r.verb.as_str().into(),
                            target: r.target.clone(),
                            state: state.into(),
                            heir,
                        }
                    })
                    .collect(),
            };
            if query.admits(&entry, kind, unit.space) {
                units.push(entry);
            }
        }
    }
    units.sort_by(|a, b| a.address.cmp(&b.address));
    let limit = query.limit as usize;
    let truncated = units.len() > limit;
    units.truncate(limit);
    let mut report = UnitsReport {
        protocol: UNITS_REPORT_PROTOCOL.into(),
        observation: UnitsObservation {
            observation_id: String::new(),
            observed_at: context.observed_at,
            source_digest,
        },
        query: query.echo(),
        units,
        diagnostics,
        truncated,
    };
    report.observation.observation_id = digest::units_observation_id(&report);
    Ok(report)
}

/// An invalid filter or an error from the underlying requirements query.
#[derive(Debug, thiserror::Error)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-QUERY-SURFACES")]
pub enum UnitsQueryError {
    #[error(
        "the units query refuses `{value}` for `{member}`: {reason} (violates REQ spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-QUERY-SURFACES ; fix: {fix})"
    )]
    InvalidQuery {
        member: &'static str,
        value: String,
        reason: &'static str,
        fix: &'static str,
    },
    #[error(transparent)]
    Query(#[from] QueryError),
}

#[cfg(test)]
mod dialect_tests;
#[cfg(test)]
mod tests;
