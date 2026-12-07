//! Freshness of operations and changes against the current documents (PROP-080 section 4).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FRESHNESS-OF-AN-OPERATION");

use super::model::{find_section, is_tombstone, split_address};
use super::{BasePin, ChangeModel, DocumentSet, Operation, OperationClass};
use vibe_dialect::diagnostic::{TARGET_EXISTS, TARGET_MISSING};
use vibe_dialect::{Diagnostic, Severity};
use vibe_specdoc::{doc::Section, unit_digest};

/// Agreement between an authored pin and the observed target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Freshness {
    Fresh,
    Stale,
    Unknown,
}
impl Freshness {
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FRESHNESS-OF-AN-OPERATION"
    )]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fresh => "fresh",
            Self::Stale => "stale",
            Self::Unknown => "unknown",
        }
    }
}

/// The observed state of one operation, before any changes are made.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct OperationState {
    pub id: String,
    pub class: &'static str,
    pub target: String,
    pub freshness: Freshness,
    pub already_applied: bool,
    #[serde(skip_serializing)]
    pub current: String,
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FRESHNESS-OF-AN-OPERATION"
)]
pub fn operation_states(model: &ChangeModel, docs: &DocumentSet) -> Vec<OperationState> {
    model
        .operations
        .iter()
        .map(|op| state_with_mark(op, docs, already_applied(op, model, docs)))
        .collect()
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FRESHNESS-OF-AN-OPERATION"
)]
pub(crate) fn state_of(
    op: &Operation,
    payload: Option<&Section>,
    docs: &DocumentSet,
    new_id: Option<&str>,
) -> OperationState {
    state_with_mark(op, docs, already_applied_to(op, payload, docs, new_id))
}

/// Compare a single pin to the current section, including a retained tombstone.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-088#GATE-KINDS")]
pub(crate) fn pin_freshness(base: &BasePin, section: Option<&Section>) -> Freshness {
    match base {
        BasePin::Unpinned => Freshness::Unknown,
        BasePin::Absent if section.is_none() => Freshness::Fresh,
        BasePin::Digest(pin)
            if section.is_some_and(|s| !is_tombstone(s) && unit_digest(s) == *pin) =>
        {
            Freshness::Fresh
        }
        _ => Freshness::Stale,
    }
}

fn state_with_mark(op: &Operation, docs: &DocumentSet, already_applied: bool) -> OperationState {
    let section = docs.section(&op.target);
    let current = section.map(unit_digest).unwrap_or_else(|| "absent".into());
    let freshness = pin_freshness(&op.base, section);
    OperationState {
        id: op.id.clone(),
        class: op.class.as_str(),
        target: op.target.clone(),
        freshness,
        already_applied,
        current,
    }
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FRESHNESS-OF-A-CHANGE"
)]
pub fn change_freshness(states: &[OperationState]) -> Freshness {
    let mut result = Freshness::Fresh;
    for state in states.iter().filter(|s| !s.already_applied) {
        match state.freshness {
            Freshness::Stale => return Freshness::Stale,
            Freshness::Unknown => result = Freshness::Unknown,
            Freshness::Fresh => {}
        }
    }
    result
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-REPLACE")]
pub(crate) fn replaced(current: &Section, payload: &Section) -> Section {
    let mut result = payload.clone();
    result.sections.extend(
        current
            .sections
            .iter()
            .filter(|s| {
                is_tombstone(s)
                    && s.id.as_deref().is_some_and(|id| {
                        payload.id.as_deref() != Some(id)
                            && find_section(&payload.sections, id).is_none()
                    })
            })
            .cloned(),
    );
    result
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-RETEXT")]
pub(crate) fn retexted(current: &Section, payload: &Section) -> Section {
    Section {
        blocks: payload.blocks.clone(),
        ..current.clone()
    }
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#ALREADY-APPLIED")]
pub(crate) fn already_applied(op: &Operation, model: &ChangeModel, docs: &DocumentSet) -> bool {
    if op.class == OperationClass::AddDoc {
        return super::fold::created_matches(op, super::FoldInput::native(model), docs);
    }
    already_applied_to(
        op,
        model.payload_of(&op.id).map(|unit| &unit.section),
        docs,
        op.to_key.as_deref(),
    )
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#ALREADY-APPLIED")]
pub(crate) fn already_applied_to(
    op: &Operation,
    payload: Option<&Section>,
    docs: &DocumentSet,
    new_id: Option<&str>,
) -> bool {
    let parent_matches = || {
        op.parent
            .as_deref()
            .and_then(split_address)
            .is_some_and(|(_, id)| docs.parent_of(&op.target) == Some(id))
    };
    match op.class {
        OperationClass::AddDoc => false, // Needs all sibling operations; see created_matches.
        OperationClass::Add | OperationClass::Replace | OperationClass::Retext => {
            let (Some(target), Some(section)) = (docs.live_unit(&op.target), payload) else {
                return false;
            };
            let planned = match op.class {
                OperationClass::Add => {
                    return parent_matches() && unit_digest(section) == unit_digest(target);
                }
                OperationClass::Replace => replaced(target, section),
                _ => retexted(target, section),
            };
            unit_digest(&planned) == unit_digest(target)
        }
        OperationClass::Remove => docs.section(&op.target).is_none_or(is_tombstone),
        OperationClass::Rename => {
            docs.live_unit(&op.target).is_none()
                && op
                    .target
                    .split_once('#')
                    .zip(new_id)
                    .is_some_and(|((base, _), key)| {
                        docs.live_unit(&format!("{base}#{key}")).is_some()
                    })
        }
        OperationClass::Move => docs.live_unit(&op.target).is_some() && parent_matches(),
    }
}

pub const PIN_PROTOCOL: &str = "vibe-change-pin/1";
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PinRow {
    pub id: String,
    pub before: Option<String>,
    pub after: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PinReport {
    pub protocol: &'static str,
    pub change: String,
    pub operations: Vec<PinRow>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Plan pin changes without writing the delta, preserving any pin that cannot be refreshed.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#BASE-PIN")]
pub fn plan_pins(model: &ChangeModel, docs: &DocumentSet, refresh: bool) -> PinReport {
    pin_report(&model.id, &model.operations, docs, refresh)
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND")]
pub(crate) fn pin_report(
    change: &str,
    operations: &[Operation],
    docs: &DocumentSet,
    refresh: bool,
) -> PinReport {
    let mut report = PinReport {
        protocol: PIN_PROTOCOL,
        change: change.to_owned(),
        operations: Vec::new(),
        diagnostics: Vec::new(),
    };
    for op in operations {
        let before = op.base.as_wire().map(str::to_owned);
        let mut after = before.clone();
        if refresh || before.is_none() {
            let pin = if matches!(op.class, OperationClass::Add | OperationClass::AddDoc) {
                if docs.is_taken(&op.target) {
                    Err((
                        TARGET_EXISTS,
                        "the target id is already taken, so this add gets no pin",
                    ))
                } else {
                    Ok("absent".to_owned())
                }
            } else {
                docs.live_unit(&op.target).map(unit_digest).ok_or((
                    TARGET_MISSING,
                    "the target unit is missing, so this operation gets no pin",
                ))
            };
            match pin {
                Ok(pin) => after = Some(pin),
                Err((code, message)) => report.diagnostics.push(Diagnostic {
                    severity: Severity::Warning,
                    code,
                    message: message.into(),
                    file: split_address(&op.target)
                        .and_then(|(path, _)| docs.get(&path))
                        .map(|d| d.path.clone()),
                    start_line: None,
                    end_line: None,
                    address: Some(op.target.clone()),
                    fix: Some("check the target of this operation in delta.toml".into()),
                }),
            }
        }
        report.operations.push(PinRow {
            id: op.id.clone(),
            before,
            after,
        });
    }
    report
}
