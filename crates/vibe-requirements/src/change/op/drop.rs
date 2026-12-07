//! Drop the manifest reference first. An interruption can leave an orphan, never a dangling reference.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS");
use super::*;
use crate::change::{OperationClass, operation_states, read_documents};
use vibe_core::manifest::change::{CLOSURE_FILE, drop_delta_operation};

pub fn drop_pending(selected: &SelectedWorkspace, id: &str, op_id: &str) -> ChangeOpReport {
    let name = id.strip_prefix("native:").unwrap_or(id);
    let result = (|| {
        let names = read_dialect_changes(selected).map_err(unsupported)?;
        if !matches!(resolve(&names, id).map_err(unsupported)?, Named::Native(_)) {
            return Err(unsupported("not a native change"));
        }
        let held = HeldChange::open(selected, name).map_err(unsupported)?;
        let dir = held.directory();
        let _lock = dir.create_delta_lock().map_err(unsupported)?;
        let ensure_open = || {
            if dir.child_kind(CLOSURE_FILE).map_err(unsupported)?.is_none() {
                Ok(())
            } else {
                Err(unsupported("change already closed"))
            }
        };
        ensure_open()?;
        let read = held.read_model().map_err(unsupported)?;
        let model = read.model();
        let op = model
            .operations
            .iter()
            .find(|r| r.id == op_id)
            .ok_or_else(|| unsupported("unknown operation id"))?;
        let docs = read_documents(selected, model).map_err(unsupported)?;
        if operation_states(model, &docs)
            .iter()
            .any(|r| r.id == op_id && r.already_applied)
        {
            return Err(unsupported("operation already applied"));
        }
        let renamed = op
            .to_key
            .as_ref()
            .and_then(|k| op.target.split_once('#').map(|(d, _)| format!("{d}#{k}")));
        for other in model.operations.iter().filter(|r| r.id != op_id) {
            for addr in std::iter::once(&other.target)
                .chain(&other.parent)
                .chain(&other.heir)
            {
                if addr == &op.target
                    || renamed.as_ref() == Some(addr)
                    || (op.class == OperationClass::AddDoc
                        && addr.split_once('#').is_some_and(|(d, _)| d == op.target))
                {
                    return Err(unsupported(format!(
                        "operation {} depends on {}",
                        other.id, op_id
                    )));
                }
            }
        }
        let project = Project::open(&selected.selected_root).map_err(unsupported)?;
        let filename = format!("{op_id}.xml");
        let owned = format!("payload/{filename}");
        let cleanup = if op.payload.as_ref() == Some(&owned)
            && !model
                .operations
                .iter()
                .any(|r| r.id != op_id && r.payload.as_ref() == Some(&owned))
        {
            let parent = dir.open_child("payload").map_err(unsupported)?;
            let (proof, _) = project
                .inspect_file_in(&parent, &filename)
                .map_err(unsupported)?
                .ok_or_else(|| unsupported("missing payload"))?;
            if project
                .read_source_bytes_in(&parent, &filename)
                .map_err(unsupported)?
                .as_deref()
                != model.payload_of(op_id).map(|p| p.bytes.as_slice())
            {
                return Err(unsupported("payload changed"));
            }
            Some((parent, proof))
        } else {
            None
        };
        let candidate = drop_delta_operation(
            model
                .delta_text
                .as_deref()
                .ok_or_else(|| unsupported("missing delta"))?,
            &model.manifest,
            op_id,
        )
        .map_err(unsupported)?;
        let mut stage = project
            .prepare_in(dir, DELTA_FILE, candidate.as_bytes(), None)
            .map_err(unsupported)?;
        read.recheck().map_err(unsupported)?;
        ensure_open()?;
        stage.commit_replace().map_err(unsupported)?;
        if let Some((parent, proof)) = cleanup {
            project
                .remove_file_proved_in(&parent, &filename, &proof)
                .map_err(unsupported)?;
        }
        Ok((op.clone(), vec![]))
    })();
    ChangeOpReport::result(name, result)
}
