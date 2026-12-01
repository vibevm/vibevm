//! The consent gate of an adapter's privileged verbs (PROP-075
//! `#PLATFORM-ADAPTER`): vibe never elevates a process itself, and a verb
//! the package lists in `elevated` runs only when the invocation consented.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-075#PLATFORM-ADAPTER");

use vibe_core::manifest::EcosystemDecl;

use super::Target;
use crate::error::{AppError, StepError};

/// Refuse the run, before anything happens, when an adapter that would
/// actually run the verb lists it in `elevated` and the invocation did not
/// pass `--elevate`. `lists[i]` is the item list of `adapters[i]`.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-075#PLATFORM-ADAPTER")]
pub(super) fn refuse_unconsented(
    target: &Target<'_>,
    adapters: &[EcosystemDecl],
    lists: &[Vec<String>],
) -> Result<(), AppError> {
    if target.elevate {
        return Ok(());
    }
    for (adapter, list) in adapters.iter().zip(lists) {
        let runs = adapter.verb(target.verb).is_some()
            && !(target.verb.skips_empty_list() && list.is_empty());
        if runs && adapter.needs_elevation(target.verb) {
            return Err(StepError::EcosystemElevationRequired {
                slot: target.slot.to_owned(),
                id: adapter.id.clone(),
                verb: target.verb.as_str().to_owned(),
                command: format!("{} --elevate", target.retry(&adapter.id, list)),
            }
            .into());
        }
    }
    Ok(())
}
