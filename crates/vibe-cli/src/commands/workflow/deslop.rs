//! Consumer mutation is available only through the explicit managed ACK adapter.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-BEHAVIORAL-WITNESS-AND-FOLD");
use super::*;
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-BEHAVIORAL-WITNESS-AND-FOLD"
)]
pub(super) fn apply_ack(
    store: &Store,
    req: &MutationRequest,
    n: u64,
    input: &[u8],
    today: &str,
) -> Result<Value> {
    vibe_workflow::tracks::deslop::release::ack_deslop(store, req, n, input, today)
}
