#![deny(unsafe_code)]
//! Plan a fold against the current documents, without modifying them.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-STEPS");

use super::super::{
    ChangeModel, DocumentForm, DocumentSet, Freshness, Operation, OperationClass, OperationState,
    change_freshness, freshness::state_of, model::split_address,
};
use super::{
    effect::Working,
    input::{FoldInput, IdentityPolicy},
    invariants,
    preflight::{self, PreparedNative, WritablePreview},
    report::{FOLD_PLAN_PROTOCOL, FoldPlan, OperationOutcome, PlannedOperation, WouldDrop},
};
use std::collections::{BTreeMap, BTreeSet};
use vibe_dialect::diagnostic::{
    ALREADY_APPLIED, CHILD_UNACCOUNTED, CONFLICTING_OPERATIONS, DUPLICATE_KEY, INVALID_KEY,
    STALE_BASE, TARGET_EXISTS, TARGET_MISSING, UNIT_RULE_VIOLATED, UNPINNED_BASE,
    UNSUPPORTED_TARGET_FORMAT,
};
use vibe_dialect::{Diagnostic, Severity};
use vibe_specdoc::doc::SpecDoc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TouchedUnit {
    pub document: String,
    pub id: String,
    pub digest: String,
}

#[derive(Debug, Clone)]
pub struct FoldEvaluation {
    pub plan: FoldPlan,
    pub(super) views: BTreeMap<String, (usize, super::OperationView)>,
    pub writable_preview: WritablePreview,
    pub(super) native_files: Option<PreparedNative>,
    pub documents: BTreeMap<String, SpecDoc>,
    pub touched: Vec<TouchedUnit>,
    /// Before addresses of live requirements changed, relocated, or retired by this fold.
    pub affected_addresses: Vec<String>,
    /// After addresses introduced into the live requirement set by this fold.
    pub new_addresses: Vec<String>,
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-ORDER")]
pub(crate) fn fold_order(operations: &[Operation]) -> Vec<&Operation> {
    let mut ordered: Vec<_> = operations.iter().collect();
    ordered.sort_by_key(|op| {
        (
            match op.class {
                OperationClass::AddDoc => -1,
                OperationClass::Rename => 0,
                OperationClass::Remove => 1,
                OperationClass::Replace | OperationClass::Retext => 2,
                OperationClass::Move => 3,
                OperationClass::Add => 4,
            },
            op.id.as_str(),
        )
    });
    ordered
}

fn parent_exists(op: &Operation, docs: &DocumentSet) -> bool {
    let Some(parent) = op.parent.as_deref() else {
        return false;
    };
    match split_address(parent) {
        Some((document, None)) => docs.get(&document).is_some(),
        Some((_, Some(_))) => docs.live_unit(parent).is_some(),
        None => false,
    }
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-TARGET-STATE")]
fn target_refusal(
    op: &Operation,
    docs: &DocumentSet,
    renamed_to: Option<&str>,
) -> Option<&'static str> {
    use OperationClass::*;
    match op.class {
        AddDoc if split_address(&op.target).is_some_and(|(doc, _)| docs.get(&doc).is_some()) => {
            Some(TARGET_EXISTS)
        }
        Add if docs.is_taken(&op.target) => Some(TARGET_EXISTS),
        Replace | Retext | Rename | Move if docs.live_unit(&op.target).is_none() => {
            Some(TARGET_MISSING)
        }
        Rename if renamed_to.is_none() => Some(INVALID_KEY),
        Rename if renamed_to.is_some_and(|address| docs.is_taken(address)) => Some(TARGET_EXISTS),
        Add | Move if !parent_exists(op, docs) => Some(TARGET_MISSING),
        _ => None,
    }
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-FRESHNESS-GATE")]
fn decide(
    op: &Operation,
    state: &OperationState,
    docs: &DocumentSet,
    renamed_to: Option<&str>,
    allow_unpinned: bool,
) -> (OperationOutcome, Option<&'static str>) {
    if state.already_applied {
        return (OperationOutcome::AlreadyApplied, None);
    }
    let code = match state.freshness {
        Freshness::Stale => Some(STALE_BASE),
        Freshness::Unknown if !allow_unpinned => Some(UNPINNED_BASE),
        _ => target_refusal(op, docs, renamed_to),
    };
    match code {
        Some(code) => (OperationOutcome::Refused, Some(code)),
        None => (OperationOutcome::Apply, None),
    }
}

enum EffectRefusal {
    Missing,
    Drops(Vec<String>),
    DuplicateKey,
    Rule(&'static str),
}

fn checked_effect(
    working: &mut Working,
    input: FoldInput<'_>,
    docs: &DocumentSet,
    op: &Operation,
    removed: &BTreeSet<(String, String)>,
) -> Result<(), EffectRefusal> {
    let (path, _) = split_address(&op.target).ok_or(EffectRefusal::Missing)?;
    let payload = input.payload_of(&op.id).map(|p| &p.section);
    if op.class == OperationClass::AddDoc {
        let title = payload.ok_or(EffectRefusal::Missing)?.title.clone();
        working.documents.insert(
            path,
            SpecDoc {
                title: Some(vibe_specdoc::doc::Title {
                    text: title,
                    id: None,
                }),
                ..Default::default()
            },
        );
        return Ok(());
    }
    if op.class == OperationClass::Replace {
        let old = docs.live_unit(&op.target).ok_or(EffectRefusal::Missing)?;
        let missing =
            invariants::unaccounted(old, payload.ok_or(EffectRefusal::Missing)?, &path, removed);
        if !missing.is_empty() {
            return Err(EffectRefusal::Drops(missing));
        }
    }
    let before = working
        .documents
        .get(&path)
        .cloned()
        .ok_or(EffectRefusal::Missing)?;
    working
        .apply(op, payload, input.policy)
        .map_err(|_| EffectRefusal::Missing)?;
    let now = working.documents.get(&path).ok_or(EffectRefusal::Missing)?;
    let violations = invariants::new_violations(&before, now);
    let form = match input.policy {
        IdentityPolicy::Title => DocumentForm::Xml,
        IdentityPolicy::Identity => docs.get(&path).map_or(DocumentForm::Xml, |d| d.form),
    };
    let refusal = if violations
        .iter()
        .any(|v| matches!(v.rule, vibe_specdoc::UnitRule::SiblingKeysDiffer))
    {
        EffectRefusal::DuplicateKey
    } else if let Some(first) = violations.first() {
        EffectRefusal::Rule(invariants::rule_name(&first.rule))
    } else if !invariants::reads_back(now, form) {
        EffectRefusal::Rule("ids-unique")
    } else {
        return Ok(());
    };
    working.restore(path, before, op);
    Err(refusal)
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-NATIVE-CHANGE-TARGETS-NATIVE-DOCUMENTS"
)]
fn lowered_source<'a>(op: &Operation, docs: &'a DocumentSet) -> Option<&'a (String, String)> {
    if docs.mounts.is_empty() {
        return None;
    }
    let target = split_address(&op.target);
    let parent = op.parent.as_deref().and_then(split_address);
    let segments = [target.as_ref(), parent.as_ref()]
        .map(|address| address.and_then(|(path, _)| path.split('/').next()));
    docs.mounts
        .iter()
        .find(|(mount, _)| segments.contains(&Some(mount.as_str())))
}

fn wording(code: &str) -> (&'static str, Option<&'static str>) {
    match code {
        CHILD_UNACCOUNTED => (
            "the replacement drops child units:",
            Some(
                "put the missing children into the payload or remove them with their own operation",
            ),
        ),
        DUPLICATE_KEY => (
            "the result has two sibling units with one key",
            Some("give the sibling units different keys"),
        ),
        UNIT_RULE_VIOLATED => (
            "the result breaks the unit rule",
            Some("correct the payload so that the result keeps the unit rules"),
        ),
        CONFLICTING_OPERATIONS => (
            "this operation contradicts another operation of the same change",
            Some("keep one operation per unit and do not touch a unit the change removes"),
        ),
        ALREADY_APPLIED => (
            "the documents already hold the result of this operation",
            None,
        ),
        STALE_BASE => (
            "the unit changed after this operation was pinned",
            Some(
                "read the unit as it is now, correct the payload, then run vibe change pin --refresh",
            ),
        ),
        UNPINNED_BASE => (
            "this operation has no pin",
            Some("run vibe change pin, or apply with --allow-unpinned"),
        ),
        TARGET_EXISTS => (
            "the id this operation wants is taken",
            Some("use another id or remove the existing unit first"),
        ),
        TARGET_MISSING => (
            "the target or parent unit is missing",
            Some("check the address against the current document"),
        ),
        INVALID_KEY => (
            "to_key gives no valid id",
            Some("use a to_key matching [A-Za-z][A-Za-z0-9_-]*"),
        ),
        _ => unreachable!("only fold decision codes have wording"),
    }
}

/// Evaluate the ordered operations against a single observation of their documents.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-STEPS")]
pub fn plan_fold(model: &ChangeModel, docs: &DocumentSet, allow_unpinned: bool) -> FoldEvaluation {
    let mut evaluation = plan_input(FoldInput::native(model), docs, allow_unpinned);
    preflight::native(&mut evaluation, docs);
    crate::change::landing::populate(&mut evaluation.plan, &model.payload, &model.normative_items);
    if evaluation.plan.refused() {
        evaluation.native_files = None;
        if evaluation.writable_preview == WritablePreview::CheckedOk {
            evaluation.writable_preview = WritablePreview::CheckedRefused;
        }
    }
    super::addresses::project(&mut evaluation, docs);
    evaluation
}

/// Plan a change using the identity policy of its target documents.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-STEPS")]
pub fn plan_input(
    input: FoldInput<'_>,
    docs: &DocumentSet,
    allow_unpinned: bool,
) -> FoldEvaluation {
    let states: Vec<_> = input
        .operations
        .iter()
        .map(|op| {
            let mut state = state_of(
                op,
                input.payload_of(&op.id).map(|p| &p.section),
                docs,
                input.new_id(op).as_deref(),
            );
            if op.class == OperationClass::AddDoc {
                state.already_applied = super::created_matches(op, input, docs);
            }
            state
        })
        .collect();
    let freshness = change_freshness(&states);
    let by_id: BTreeMap<_, _> = states
        .iter()
        .map(|state| (state.id.as_str(), state))
        .collect();
    let mut operations = Vec::with_capacity(states.len());
    let mut diagnostics = Vec::new();
    let conflicts = super::conflicts::conflicting(input.operations, docs, input.policy);
    let mut working = Working::from_set(docs);
    let removed = input
        .operations
        .iter()
        .filter(|op| op.class == OperationClass::Remove)
        .filter_map(|op| {
            let (doc, id) = split_address(&op.target)?;
            Some((doc, id?))
        })
        .collect();
    let mut would_drop = Vec::new();
    let mut views = BTreeMap::new();
    for op in fold_order(input.operations) {
        let state = by_id[op.id.as_str()];
        let renamed_to = if op.class == OperationClass::Rename {
            op.target
                .split_once('#')
                .zip(input.new_id(op))
                .map(|((base, _), key)| format!("{base}#{key}"))
        } else {
            None
        };
        let mut mount_diagnostic = None;
        let (outcome, code) = if conflicts.contains(&op.id) {
            (OperationOutcome::Refused, Some(CONFLICTING_OPERATIONS))
        } else if input.policy == IdentityPolicy::Identity
            && let Some((mount, directory)) = lowered_source(op, docs)
        {
            mount_diagnostic = Some((
                format!(
                    "the operation names the lowered tree `{mount}` of the dialect source `{directory}`; a native change cannot change it"
                ),
                Some("change these units through a change of that dialect"),
            ));
            (OperationOutcome::Refused, Some(UNSUPPORTED_TARGET_FORMAT))
        } else {
            let verdict = decide(op, state, docs, renamed_to.as_deref(), allow_unpinned);
            if op.class == OperationClass::Add
                && verdict.1 == Some(TARGET_MISSING)
                && op
                    .parent
                    .as_deref()
                    .and_then(split_address)
                    .is_some_and(|(d, id)| id.is_none() && working.documents.contains_key(&d))
            {
                (OperationOutcome::Apply, None)
            } else {
                verdict
            }
        };
        let result_address = renamed_to.as_deref().unwrap_or(&op.target);
        let source = if outcome == OperationOutcome::AlreadyApplied {
            result_address
        } else {
            &op.target
        };
        let (before, old_parent) = working.snapshot(source, input).unzip();
        let (outcome, code, detail) = if outcome == OperationOutcome::Apply
            && let Err(refusal) = checked_effect(&mut working, input, docs, op, &removed)
        {
            let (code, detail) = match refusal {
                EffectRefusal::Missing => (TARGET_MISSING, None),
                EffectRefusal::DuplicateKey => (DUPLICATE_KEY, None),
                EffectRefusal::Rule(name) => (UNIT_RULE_VIOLATED, Some(name.to_owned())),
                EffectRefusal::Drops(missing) => {
                    let detail = missing.join(", ");
                    would_drop.push(WouldDrop {
                        operation: op.id.clone(),
                        target: op.target.clone(),
                        missing,
                    });
                    (CHILD_UNACCOUNTED, Some(detail))
                }
            };
            (OperationOutcome::Refused, Some(code), detail)
        } else {
            (outcome, code, None)
        };
        let after = match outcome {
            OperationOutcome::AlreadyApplied => before.clone(),
            OperationOutcome::Apply => working.snapshot(result_address, input).map(|(s, _)| s),
            _ => None,
        };
        views.insert(
            op.id.clone(),
            (
                operations.len(),
                super::OperationView {
                    before,
                    after,
                    old_parent: old_parent.flatten(),
                },
            ),
        );
        if let Some((severity, diagnostic_code)) =
            code.map(|c| (Severity::Error, c)).or_else(|| {
                (outcome == OperationOutcome::AlreadyApplied)
                    .then_some((Severity::Info, ALREADY_APPLIED))
            })
        {
            let (message, fix) = mount_diagnostic.unwrap_or_else(|| {
                let (message, fix) = wording(diagnostic_code);
                (
                    match detail {
                        Some(detail) => format!("{message} {detail}"),
                        None => message.into(),
                    },
                    fix,
                )
            });
            diagnostics.push(Diagnostic {
                severity,
                code: diagnostic_code,
                message,
                file: split_address(&op.target)
                    .and_then(|(path, _)| docs.get(&path))
                    .map(|d| d.path.clone()),
                start_line: None,
                end_line: None,
                address: Some(op.target.clone()),
                fix: fix.map(str::to_owned),
            });
        }
        operations.push(PlannedOperation {
            id: op.id.clone(),
            class: op.class.as_str(),
            target: op.target.clone(),
            parent: op.parent.clone(),
            freshness: state.freshness,
            outcome,
            code,
            base: op.base.as_wire().map(str::to_owned),
            current: state.current.clone(),
            planned: None,
            renamed_to,
        });
    }
    if let Some(finish) = input.finish {
        let named: BTreeSet<_> = input
            .operations
            .iter()
            .filter_map(|op| split_address(&op.target).map(|(doc, _)| doc))
            .collect();
        for (key, doc) in &mut working.documents {
            if named.contains(key) {
                finish(key, doc);
            }
        }
    }
    let mut touched = Vec::new();
    let mut changed = std::collections::BTreeSet::new();
    for row in &mut operations {
        if row.outcome == OperationOutcome::Refused {
            continue;
        }
        let target = working.final_unit(&row.target);
        row.planned = target.as_ref().map(|unit| unit.digest.clone());
        if row.outcome == OperationOutcome::Apply {
            changed.extend(split_address(&row.target).map(|(doc, _)| doc));
            touched.extend(
                row.renamed_to
                    .as_deref()
                    .and_then(|addr| working.final_unit(addr)),
            );
            touched.extend(target);
        }
    }
    working.documents.retain(|doc, _| changed.contains(doc));
    let mut evaluation = FoldEvaluation {
        plan: FoldPlan {
            protocol: FOLD_PLAN_PROTOCOL,
            change: input.id.to_owned(),
            freshness,
            operations,
            landing_map: Vec::new(),
            would_drop,
            diagnostics,
        },
        writable_preview: WritablePreview::UncheckedRefusedPlan,
        native_files: None,
        views,
        documents: working.documents,
        touched,
        affected_addresses: Vec::new(),
        new_addresses: Vec::new(),
    };
    super::addresses::project(&mut evaluation, docs);
    evaluation
}
