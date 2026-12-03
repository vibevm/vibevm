//! Selection is verified before setup or any session mutation.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-DIALECT-BRIDGE");
use super::*;
use vibe_workflow::model::ControlLevel;
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-DIALECT-BRIDGE"
)]
pub(super) fn start(
    p: &Project,
    store: &Store,
    track: WorkflowTrack,
    file: Option<&str>,
    key: String,
    level: Option<ControlLevel>,
    storage: StorageKind,
) -> Result<Value> {
    let level = ProjectPolicy::load(p)?.level(level, None)?;
    frontier::start_selected(
        store,
        &request(
            session_id(&key)?,
            None,
            None,
            Operation::Start {
                creation_key: key,
                track,
                control_level: level,
                storage,
                destination_id: destination_id(storage),
            },
        ),
        file,
    )
}
