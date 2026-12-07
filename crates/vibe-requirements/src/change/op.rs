specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-PAYLOAD-AND-OPID");

mod drop;
pub use drop::drop_pending;
mod payload;
mod pin;
pub use payload::{BodyInput, PayloadInput, UnitFields};

use super::{HeldChange, Named, Operation, read_dialect_changes, resolve};
use serde::{Serialize, Serializer};
use std::{collections::HashSet, fmt::Display, io::ErrorKind};
use vibe_core::manifest::change::{DELTA_FILE, DeltaErrorKind, append_delta_operation};
use vibe_dialect::{
    Diagnostic, Severity,
    diagnostic::{CONCURRENT_MANIFEST_EDIT, TARGET_EXISTS, UNSUPPORTED_CONSTRUCT},
};
use vibe_safefs::{CommitFailure, Project, ProofRefusal};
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

type Appended = (Operation, Vec<Diagnostic>);
type Refusal = (&'static str, String, &'static str);
fn unsupported(error: impl Display) -> Refusal {
    (
        UNSUPPORTED_CONSTRUCT,
        error.to_string(),
        "check the selected native change, delta and operation arguments",
    )
}
impl ChangeOpReport {
    fn result(id: &str, result: Result<Appended, Refusal>) -> Self {
        let (operation, diagnostics) = match result {
            Ok((op, diagnostics)) => (Some(op), diagnostics),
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
    payload: Option<PayloadInput>,
    pin: bool,
) -> ChangeOpReport {
    append_with(selected, id, explicit, op, payload, pin, || Ok(()))
}

fn append_with(
    selected: &SelectedWorkspace,
    id: &str,
    explicit: Option<&str>,
    op: Operation,
    payload: Option<PayloadInput>,
    pin: bool,
    before_manifest: impl FnOnce() -> Result<(), Refusal>,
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
        append_locked(selected, &held, explicit, op, payload, pin, before_manifest)
    })();
    ChangeOpReport::result(name, result)
}

fn append_locked(
    selected: &SelectedWorkspace,
    held: &HeldChange,
    explicit: Option<&str>,
    mut op: Operation,
    payload: Option<PayloadInput>,
    pin: bool,
    before_manifest: impl FnOnce() -> Result<(), Refusal>,
) -> Result<Appended, Refusal> {
    if held
        .directory()
        .child_kind(vibe_core::manifest::change::CLOSURE_FILE)
        .map_err(unsupported)?
        .is_some()
    {
        return Err(unsupported("change already closed"));
    }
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
    op.base = super::BasePin::Unpinned;
    let filename = format!("{}.xml", op.id);
    op.payload = payload.as_ref().map(|_| format!("payload/{filename}"));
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
    let xml = payload
        .map(|input| input.render(selected, model, &op))
        .transpose()?;
    if let Some(xml) = &xml {
        super::model::validate_payload(&op, xml.as_bytes()).map_err(unsupported)?;
    }
    let (candidate, appended) = pin::finalize(selected, model, &op, candidate, pin)?;
    let project = Project::open(&selected.selected_root).map_err(unsupported)?;
    let mut stage = project
        .prepare_in(held.directory(), DELTA_FILE, candidate.as_bytes(), None)
        .map_err(unsupported)?;
    let recheck = || {
        read.recheck().map_err(|_| {
            (
                CONCURRENT_MANIFEST_EDIT,
                "delta.toml changed during the operation".into(),
                "retry the operation",
            )
        })
    };
    let publish = |stage: &mut vibe_safefs::PreparedFile| {
        if before.is_none() {
            stage.commit_new()
        } else {
            stage.commit_replace()
        }
    };
    let mut manifest_published = false;
    if let Some(xml) = xml {
        let parent = held.directory();
        let (dir, created) = parent
            .ensure_child_recording("payload")
            .map_err(unsupported)?;
        let proof = dir.proof().map_err(unsupported)?;
        let occupied = || {
            (
                TARGET_EXISTS,
                format!("payload/{filename} is occupied"),
                "choose an unused payload name",
            )
        };
        let result = (|| {
            if dir.child_kind(&filename).map_err(unsupported)?.is_some() {
                return Err(occupied());
            }
            let mut payload = project
                .prepare_in(&dir, &filename, xml.as_bytes(), None)
                .map_err(unsupported)?;
            recheck()?;
            let (mut receipt, result) = match payload.commit_new() {
                Ok(receipt) => {
                    let result = (|| {
                        before_manifest()?;
                        recheck()?;
                        if parent
                            .open_child("payload")
                            .and_then(|d| d.proof())
                            .map_err(unsupported)?
                            != proof
                            || !receipt.matches_current().map_err(unsupported)?
                        {
                            return Err(unsupported("published payload changed"));
                        }
                        let result = publish(&mut stage);
                        manifest_published =
                            matches!(result, Ok(_) | Err(CommitFailure::Published { .. }));
                        result.map(|_| ()).map_err(unsupported)
                    })();
                    (receipt, result)
                }
                Err(CommitFailure::BeforePublication(e)) => {
                    return Err(
                        if dir.child_kind(&filename).map_err(unsupported)?.is_some() {
                            occupied()
                        } else {
                            unsupported(e)
                        },
                    );
                }
                Err(CommitFailure::Published { receipt, source }) => {
                    (*receipt, Err(unsupported(source)))
                }
            };
            if let Err(mut failure) = result {
                if !manifest_published {
                    let cleanup = receipt.undo_under_guard(&project);
                    if let Err(e) = cleanup {
                        failure.1 += &format!(
                            "; cleanup of {} refused: {}; stage {:?}",
                            receipt.path().display(),
                            e,
                            receipt.stage_path()
                        );
                    }
                }
                return Err(failure);
            }
            Ok(())
        })();
        drop(dir);
        if let Err(mut failure) = result {
            if created
                && !manifest_published
                && let Err(e) = project.remove_dir_proved_in(parent, "payload", &proof)
                && !matches!(e, ProofRefusal::NotEmpty { .. })
            {
                failure.1 += &format!("; {e}");
            }
            return Err(failure);
        }
    } else {
        before_manifest()?;
        recheck()?;
        publish(&mut stage).map_err(unsupported)?;
    }
    Ok(appended)
}

#[cfg(test)]
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS")]
fn foundation_payload_transaction() {
    use super::{
        BasePin, OperationClass,
        documents_cases::{ID, project},
    };
    use std::fs;
    let preimage = "schema=1 # retained\n";
    let root = project(preimage, &[], "");
    let selected = vibe_workspace::Workspace::discover_selected(root.path()).unwrap();
    let held = HeldChange::open(&selected, ID).unwrap();
    let dir = held.directory();
    fs::remove_dir(dir.join("payload")).unwrap();
    let path = dir.join("payload").join("op-001.xml");
    let op = Operation {
        id: String::new(),
        class: OperationClass::Retext,
        target: "spec://org.fixture/alpha/common/SESSION#A".into(),
        parent: None,
        reason: None,
        heir: None,
        to_key: None,
        payload: None,
        base: BasePin::Unpinned,
    };
    let _guard = dir.create_delta_lock().unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let parent = dir.join("payload");
        let err = append_locked(
            &selected,
            &held,
            None,
            op.clone(),
            Some(PayloadInput::Retext(None)),
            false,
            || {
                fs::set_permissions(&parent, fs::Permissions::from_mode(0o555)).unwrap();
                Err(unsupported("injected refusal"))
            },
        )
        .unwrap_err();
        if parent.exists() {
            // Privileged runs can unlink despite directory mode.
            fs::set_permissions(&parent, fs::Permissions::from_mode(0o755)).unwrap();
            assert!(
                path.exists() && err.1.contains(path.to_str().unwrap()),
                "{err:?}"
            );
            fs::remove_file(&path).unwrap();
            fs::remove_dir(&parent).unwrap();
        }
        assert_eq!(fs::read_to_string(dir.join(DELTA_FILE)).unwrap(), preimage);
    }
    for swap in [false, true] {
        let err = append_locked(
            &selected,
            &held,
            None,
            op.clone(),
            Some(PayloadInput::Retext(None)),
            false,
            || {
                assert_eq!(
                    append(
                        &selected,
                        ID,
                        None,
                        op.clone(),
                        Some(PayloadInput::Retext(None)),
                        false
                    )
                    .diagnostics[0]
                        .code,
                    CONCURRENT_MANIFEST_EDIT
                );
                assert!(dir.join("delta.lock").is_file());
                let bytes = fs::read(&path).unwrap();
                if swap {
                    fs::rename(&path, dir.join("aside")).unwrap();
                    fs::write(&path, bytes).unwrap();
                }
                Err(unsupported("injected refusal"))
            },
        )
        .unwrap_err();
        assert_eq!(fs::read_to_string(dir.join(DELTA_FILE)).unwrap(), preimage);
        assert_eq!(dir.join("payload").exists(), swap);
        if swap {
            assert!(err.1.contains("op-001.xml"));
            assert_eq!(
                fs::read(&path).unwrap(),
                fs::read(dir.join("aside")).unwrap()
            );
        }
    }
}
