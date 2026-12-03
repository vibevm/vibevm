specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-PAYLOAD-AND-OPID");

use super::{HeldChange, Named, Operation, read_dialect_changes, resolve};
use serde::{Serialize, Serializer};
use std::{collections::HashSet, fmt::Display, io::ErrorKind};
use vibe_core::manifest::change::{DELTA_FILE, DeltaErrorKind, append_delta_operation};
use vibe_dialect::{
    Diagnostic, Severity,
    diagnostic::{CONCURRENT_MANIFEST_EDIT, TARGET_EXISTS, UNSUPPORTED_CONSTRUCT},
};
use vibe_safefs::Project;
use vibe_workspace::SelectedWorkspace;

/// The closed `change op` response, with an empty operation object on refusal.
#[derive(Serialize)]
pub struct ChangeOpReport {
    pub protocol: &'static str,
    pub change: String,
    #[serde(serialize_with = "operation_object")]
    pub operation: Option<Operation>,
    pub diagnostics: Vec<Diagnostic>,
}

fn operation_object<S: Serializer>(op: &Option<Operation>, s: S) -> Result<S::Ok, S::Error> {
    s.collect_map(op.iter().flat_map(Operation::wire_fields))
}

type Refusal = (&'static str, String, &'static str);
fn unsupported(error: impl Display) -> Refusal {
    (
        UNSUPPORTED_CONSTRUCT,
        error.to_string(),
        "check the selected native change, delta and operation arguments",
    )
}
impl ChangeOpReport {
    fn result(id: &str, result: Result<Operation, Refusal>) -> Self {
        let (operation, diagnostics) = match result {
            Ok(op) => (Some(op), vec![]),
            Err((code, message, fix)) => (
                None,
                vec![Diagnostic {
                    severity: Severity::Error,
                    code,
                    message,
                    file: None,
                    start_line: None,
                    end_line: None,
                    address: None,
                    fix: Some(fix.into()),
                }],
            ),
        };
        Self {
            protocol: "vibe-change-op/1",
            change: id.into(),
            operation,
            diagnostics,
        }
    }

    /// Report a failure selecting the workspace before an operation can be composed.
    #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-REPORT")]
    pub fn unavailable(id: &str, error: impl Display) -> Self {
        Self::result(id, Err(unsupported(error)))
    }
}

/// Append under the same change lock used by native pin writers.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-PAYLOAD-AND-OPID"
)]
pub fn append(
    selected: &SelectedWorkspace,
    id: &str,
    explicit: Option<&str>,
    op: Operation,
) -> ChangeOpReport {
    let name = id.strip_prefix("native:").unwrap_or(id);
    let result = (|| {
        let names = read_dialect_changes(selected).map_err(unsupported)?;
        match resolve(&names, id).map_err(unsupported)? {
            Named::Native(_) => (),
            Named::Dialect(_) => {
                return Err(unsupported("operation authoring requires a native change"));
            }
        }
        let held = HeldChange::open(selected, name).map_err(unsupported)?;
        let _guard = held.directory().create_delta_lock().map_err(|e| {
            if e.kind() == ErrorKind::AlreadyExists {
                (
                    CONCURRENT_MANIFEST_EDIT,
                    "delta.lock is held".into(),
                    "retry when the other delta writer finishes",
                )
            } else {
                unsupported(e)
            }
        })?;
        append_locked(selected, &held, explicit, op)
    })();
    ChangeOpReport::result(name, result)
}

fn append_locked(
    selected: &SelectedWorkspace,
    held: &HeldChange,
    explicit: Option<&str>,
    mut op: Operation,
) -> Result<Operation, Refusal> {
    let read = held.read_model().map_err(unsupported)?;
    let model = read.model();
    op.id = match explicit {
        Some(id) => id.to_owned(),
        None => {
            let used: HashSet<_> = model.operations.iter().map(|op| op.id.as_str()).collect();
            (1..=used.len() + 1)
                .map(|n| format!("op-{n:03}"))
                .find(|id| !used.contains(id.as_str()))
                .ok_or_else(|| unsupported("no free operation id"))?
        }
    };
    let before = model.delta_text.as_deref();
    let candidate = append_delta_operation(before, &model.manifest, &op).map_err(|e| {
        if e.kind == DeltaErrorKind::DuplicateId {
            (
                TARGET_EXISTS,
                e.to_string(),
                "choose an unused --op-id or omit it",
            )
        } else {
            unsupported(e)
        }
    })?;
    let mut stage = Project::open(&selected.selected_root)
        .map_err(unsupported)?
        .prepare_in(held.directory(), DELTA_FILE, candidate.as_bytes(), None)
        .map_err(unsupported)?;
    read.recheck().map_err(|_| {
        (
            CONCURRENT_MANIFEST_EDIT,
            "delta.toml changed during the operation".into(),
            "retry the operation",
        )
    })?;
    if before.is_none() {
        stage.commit_new()
    } else {
        stage.commit_replace()
    }
    .map_err(unsupported)?;
    Ok(op)
}
