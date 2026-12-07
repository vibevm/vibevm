specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-COMMAND");

use super::{Appended, Operation, Refusal, SelectedWorkspace, unsupported};
use crate::change::{ChangeModel, freshness::pin_report, read_documents};
use vibe_core::manifest::change::{ChangeDelta, DeltaPin, plan_delta_pins};

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-PIN")]
pub(super) fn finalize(
    selected: &SelectedWorkspace,
    model: &ChangeModel,
    op: &Operation,
    mut candidate: String,
    pin: bool,
) -> Result<(String, Appended), Refusal> {
    let mut diagnostics = Vec::new();
    if pin || op.parent.is_some() || op.class == crate::change::OperationClass::AddDoc {
        let mut proposed = model.clone();
        proposed.operations.push(op.clone());
        let docs = read_documents(selected, &proposed).map_err(unsupported)?;
        if op.class == crate::change::OperationClass::AddDoc
            && crate::change::model::split_address(&op.target).is_some_and(|(doc, _)| {
                docs.get(&doc).is_some()
                    || model.operations.iter().any(|old| old.target == op.target)
            })
        {
            return Err(unsupported("document already exists or is pending"));
        }
        if let Some(parent) = &op.parent {
            let exists = crate::change::model::split_address(parent).is_some_and(|(doc, id)| {
                if id.is_none() {
                    docs.get(&doc).is_some()
                } else {
                    docs.live_unit(parent).is_some()
                }
            });
            let pending = model.operations.iter().any(|old| {
                old.class == crate::change::OperationClass::AddDoc && old.target == *parent
            });
            if !exists && !pending {
                return Err(unsupported(format!("parent {parent} is missing")));
            }
        }
        if pin {
            let report = pin_report(&model.id, std::slice::from_ref(op), &docs, false);
            let edit = report
                .operations
                .first()
                .and_then(|row| row.after.as_deref())
                .map(|base| DeltaPin {
                    operation: &op.id,
                    base,
                });
            candidate = plan_delta_pins(&candidate, &model.manifest, edit.as_slice())
                .map_err(unsupported)?
                .after;
            diagnostics = report.diagnostics;
            vibe_dialect::sort_diagnostics(&mut diagnostics);
        }
    }
    let delta = ChangeDelta::parse_str(&candidate, &model.manifest).map_err(unsupported)?;
    let row = delta
        .operations()
        .last()
        .filter(|row| row.id == op.id)
        .ok_or_else(|| unsupported("missing appended operation"))?;
    Ok((candidate, (row.clone(), diagnostics)))
}

#[cfg(test)]
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS")]
fn foundation_atomic_pin_op() {
    use super::{HeldChange, PayloadInput, append, append_with};
    use crate::change::{
        BasePin, OperationClass,
        documents_cases::{ADDR, ID, SESSION, project},
    };
    use std::{fs, sync::Barrier, thread};
    use vibe_dialect::diagnostic::CONCURRENT_MANIFEST_EDIT;
    let target = format!("{ADDR}#REQUIREMENTS");
    let preimage =
        format!("schema=1\n[[operation]]\nid='op-old'\nclass='remove'\ntarget='{target}'\n");
    let digest = vibe_specdoc::unit_digest(&vibe_specdoc::from_xml(SESSION).unwrap().sections[0]);
    for native_wins in [false, true] {
        let root = project(&preimage, &[], SESSION);
        let selected = vibe_workspace::Workspace::discover_selected(root.path()).unwrap();
        let held = HeldChange::open(&selected, ID).unwrap();
        let dir = held.directory();
        let manifest = dir.join("delta.toml");
        let payload = dir.join("payload/op-001.xml");
        let lock = dir.join("delta.lock");
        let op = Operation {
            id: String::new(),
            class: OperationClass::Retext,
            target: target.clone(),
            parent: None,
            reason: None,
            heir: None,
            to_key: None,
            payload: None,
            base: BasePin::Unpinned,
        };
        let before_commit = || {
            let (entered, release) = (Barrier::new(2), Barrier::new(2));
            thread::scope(|s| {
                let loser = s.spawn(|| {
                    entered.wait();
                    let observations = std::panic::catch_unwind(|| {
                        let selected =
                            vibe_workspace::Workspace::discover_selected(root.path()).unwrap();
                        assert_eq!(fs::read_to_string(&manifest).unwrap(), preimage);
                        let original_payload = fs::read(&payload).ok();
                        assert_eq!(original_payload.is_some(), !native_wins);
                        let original_lock = fs::read(&lock).unwrap();
                        if !native_wins {
                            let pin = HeldChange::pin(&selected, ID, true).unwrap();
                            assert_eq!(pin.diagnostics[0].code, CONCURRENT_MANIFEST_EDIT);
                        }
                        let other = append(
                            &selected,
                            ID,
                            None,
                            op.clone(),
                            Some(PayloadInput::Retext(None)),
                            true,
                        );
                        assert_eq!(other.diagnostics[0].code, CONCURRENT_MANIFEST_EDIT);
                        assert_eq!(fs::read(&lock).unwrap(), original_lock);
                        assert_eq!(fs::read(&payload).ok(), original_payload);
                        assert_eq!(fs::read_to_string(&manifest).unwrap(), preimage);
                    });
                    release.wait();
                    observations.unwrap();
                });
                entered.wait();
                release.wait();
                loser.join().unwrap();
            });
        };
        let expected = if native_wins {
            let report = held.pin_with(&selected, ID, true, before_commit).unwrap();
            assert!(report.diagnostics.is_empty());
            format!("{preimage}base = \"{digest}\"\n")
        } else {
            let report = append_with(
                &selected,
                ID,
                None,
                op.clone(),
                Some(PayloadInput::Retext(None)),
                true,
                || {
                    before_commit();
                    Ok(())
                },
            );
            assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);
            format!(
                "{preimage}[[operation]]\nid = \"op-001\"\nclass = \"retext\"\ntarget = \"{target}\"\nbase = \"{digest}\"\npayload = \"payload/op-001.xml\"\n"
            )
        };
        assert_eq!(fs::read_to_string(&manifest).unwrap(), expected);
        assert_eq!(payload.exists(), !native_wins);
        assert!(!lock.exists());
    }
}
