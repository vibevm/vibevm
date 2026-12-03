specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-REPORT");

use super::{provider::MapState, *};
use crate::change::evaluation::{EvaluationTarget, EvaluationWitness, evaluate};
use crate::units::{UnitsContext, expected_prefix};
use serde::Serialize;
use vibe_core::manifest::SpecFormat;
use vibe_workspace::SelectedWorkspace;

#[derive(Debug, Clone, Default)]
pub struct CoverageQuery {
    pub change: Option<String>,
    pub prefix: Option<String>,
}
#[derive(Debug, Clone, Serialize)]
pub struct CoverageReport {
    pub protocol: &'static str,
    pub denominator: &'static str,
    pub change: Option<String>,
    pub prefix: Option<String>,
    pub head: Option<String>,
    pub snapshot: CoverageSnapshot,
    pub rows: Vec<CoverageRow>,
}
#[derive(Debug, Clone, Serialize)]
pub struct CoverageSnapshot {
    pub evaluation_ref: String,
    pub evaluation_oid: Option<String>,
    pub map_source: &'static str,
    pub map_tree: &'static str,
    pub map_head: Option<String>,
    pub map_state: MapState,
    pub evidence_policy: &'static str,
}

fn prefix_valid(p: &str) -> bool {
    let Some(body) = p.strip_prefix("spec://") else {
        return false;
    };
    if body.starts_with('/')
        || body.contains("//")
        || body.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return false;
    }
    // Complete just the unfinished component and delegate grammar to the canonical parser.
    let suffix = if let Some((_, frag)) = body.split_once('#') {
        if frag.contains('#') {
            return false;
        }
        if frag.is_empty() || frag.ends_with('.') {
            "A"
        } else if frag.ends_with('~') {
            "r1"
        } else if frag.split_once('~').is_some_and(|(_, r)| {
            r.strip_prefix('r')
                .is_some_and(|s| s.bytes().all(|b| b == b'0'))
        }) {
            "1"
        } else {
            ""
        }
    } else {
        "x/x/x"
    };
    vibe_spec::SpecAddress::parse(&format!("{p}{suffix}")).is_ok()
}

/// Check the selector without accessing a project.
pub fn validate_query(q: &CoverageQuery) -> Result<(), CoverageError> {
    match (q.change.as_deref(), q.prefix.as_deref()) {
        (None, Some(p)) if prefix_valid(p) => Ok(()),
        (Some(c), None)
            if c.split(':').count() <= 2
                && c.split(':').all(|s| {
                    !s.chars().any(char::is_whitespace)
                        && vibe_safefs::ensure_safe_component(s).is_ok()
                }) =>
        {
            Ok(())
        }
        _ => Err(CoverageError::new(
            "expected exactly one selector: a portable change name or a valid spec:// prefix",
        )),
    }
}

fn union(affected: &[String], new: &[String]) -> BTreeSet<String> {
    affected.iter().chain(new).cloned().collect()
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR")]
pub fn coverage_query(
    selected: &SelectedWorkspace,
    q: &CoverageQuery,
    format: SpecFormat,
    evidence: &[EvidenceRecord],
    today: &str,
    provider: &dyn TraceCoverageProvider,
) -> Result<CoverageReport, CoverageError> {
    validate_query(q)?;
    let (expected, target, witness) = if let Some(change) = &q.change {
        let input = evaluate(selected, change, None, today)
            .map_err(|e| CoverageError::new(e.to_string()))?;
        (
            union(
                &input.evaluation.affected_addresses,
                &input.evaluation.new_addresses,
            ),
            input.target,
            input.witness,
        )
    } else {
        let ctx = UnitsContext {
            selected_root: selected.selected_root.clone(),
            observed_at: Default::default(),
            materialized_format: Some(format),
        };
        let (expected, witness) =
            expected_prefix(selected, q.prefix.as_deref().unwrap_or_default(), &ctx)
                .map_err(|e| CoverageError::new(e.to_string()))?;
        (expected, EvaluationTarget::WorkingTree, witness)
    };
    Ok(report(
        q,
        &expected,
        &target,
        &witness,
        provider.snapshot(&selected.workspace.root)?,
        evidence,
    ))
}

/// Join the two sets already held by review; never select or plan the change again.
pub fn coverage_for_evaluation(
    root: &Path,
    change: &str,
    affected: &[String],
    new: &[String],
    target: &EvaluationTarget,
    witness: &EvaluationWitness,
    provider: &dyn TraceCoverageProvider,
) -> Result<CoverageReport, CoverageError> {
    Ok(report(
        &CoverageQuery {
            change: Some(change.into()),
            prefix: None,
        },
        &union(affected, new),
        target,
        witness,
        provider.snapshot(root)?,
        &[],
    ))
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-IS-NOT-A-VERDICT"
)]
fn report(
    query: &CoverageQuery,
    expected: &BTreeSet<String>,
    target: &EvaluationTarget,
    witness: &EvaluationWitness,
    map: MapObservation,
    evidence: &[EvidenceRecord],
) -> CoverageReport {
    let (reference, oid, replay) = match target {
        EvaluationTarget::Replay { reference, oid } => {
            (reference.as_str(), Some(oid.clone()), true)
        }
        EvaluationTarget::WorkingTree => ("working-tree", witness.evaluation_oid.clone(), false),
    };
    let policy = if replay {
        "suppressed-replay"
    } else if map.state == MapState::Dirty {
        "suppressed-dirty"
    } else if map.state == MapState::Clean && oid.is_some() && oid == map.head {
        "eligible"
    } else {
        "suppressed-unknown"
    };
    let rows = observed_rows(expected, &map, oid.as_deref(), replay, evidence);
    CoverageReport {
        protocol: "vibe-coverage-report/1",
        denominator: if query.change.is_some() {
            "change"
        } else {
            "prefix"
        },
        change: query.change.clone(),
        prefix: query.prefix.clone(),
        head: map.head.clone(),
        snapshot: CoverageSnapshot {
            evaluation_ref: reference.into(),
            evaluation_oid: oid,
            map_source: "host_map",
            map_tree: "working-tree",
            map_head: map.head,
            map_state: map.state,
            evidence_policy: policy,
        },
        rows,
    }
}

pub fn snapshot_line(s: &CoverageSnapshot) -> String {
    let state = match s.map_state {
        MapState::Clean => "clean",
        MapState::Dirty => "dirty",
        MapState::Unknown => "unknown",
    };
    format!(
        "evaluation_ref={} evaluation_oid={} map_source={} map_tree={} map_head={} map_state={} evidence_policy={}",
        s.evaluation_ref,
        s.evaluation_oid.as_deref().unwrap_or("-"),
        s.map_source,
        s.map_tree,
        s.map_head.as_deref().unwrap_or("-"),
        state,
        s.evidence_policy
    )
}
pub fn render_text(report: &CoverageReport) -> String {
    std::iter::once(format!(
        "coverage: denominator={} rows={}",
        report.denominator,
        report.rows.len()
    ))
    .chain(std::iter::once(snapshot_line(&report.snapshot)))
    .chain(
        report
            .rows
            .iter()
            .map(|r| format!("{} state={}", r.address, r.coverage_state)),
    )
    .collect::<Vec<_>>()
    .join("\n")
}
