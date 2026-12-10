//! Verify the root before examining state or selecting any automatic fallback.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use std::path::Path;
pub(super) fn prepare(root: &Path) -> crate::Result<()> {
    crate::platform::private_parent(&root.join("daemon.json"))?;
    Ok(())
}
