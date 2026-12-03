//! Public section addresses of a single package release.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-CLASSIFICATIONS");

use std::collections::BTreeMap;
use vibe_specdoc::UnitKind;

mod baseline;
mod compare;
mod gate;
mod inventory;
mod layout_baseline;
pub use gate::gate;
pub(crate) use layout_baseline::LayoutGate;
mod lowered;
pub use baseline::local_baseline;
pub use compare::{AnchorRow, CompatReport, compare};
pub use inventory::{inventory, inventory_installed, inventory_legacy_slot};

/// The package manifest identity and its versionless public section addresses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub coordinate: String,
    pub version: semver::Version,
    pub anchors: BTreeMap<String, AnchorState>,
}

/// A missing key is absent. A void section retains its optional full heir address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnchorState {
    Live(Option<UnitKind>),
    Void(Option<String>),
}
