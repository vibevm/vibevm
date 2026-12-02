//! Argument struct for `vibe units`, the read-only units query
//! (PROP-078 ##UNITS-QUERY-SURFACES). The hub re-exports it, so
//! `crate::cli::UnitsArgs` is the address. Kind, space and limit are
//! checked by clap from the library's own lists and bounds; the prefix
//! law belongs to `UnitsQuery::try_new`.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-QUERY-SURFACES");

use std::path::PathBuf;

use clap::builder::PossibleValuesParser;
use vibe_requirements::units::{UNITS_LIMIT_MAX, UNITS_LIMIT_MIN, UnitsQuery};

/// `vibe units` — every unit that has a kind, of the selected project and
/// of every package its lock selects, with its kind, key, label, parent,
/// space and digest. Read-only: no sync, no write, no network.
#[derive(Debug, clap::Args)]
pub struct UnitsArgs {
    /// Keep the units whose address starts with this `spec://` prefix.
    #[arg(long = "address-prefix", value_name = "PREFIX")]
    pub address_prefix: Option<String>,

    /// Keep the units of this kind.
    #[arg(long, value_name = "KIND", value_parser = PossibleValuesParser::new(vibe_specdoc::UnitKind::ALL.iter().map(|kind| kind.as_str())))]
    pub kind: Option<String>,

    /// Keep the units in this space: baseline, change or closed.
    #[arg(long, value_name = "SPACE", value_parser = PossibleValuesParser::new(vibe_facts::UnitSpace::ALL.iter().map(|space| space.as_str())))]
    pub space: Option<String>,

    /// Keep the units whose key equals this text exactly.
    #[arg(long, value_name = "TEXT")]
    pub key: Option<String>,

    /// Maximum number of units, 1 to 256.
    #[arg(long, value_name = "N", default_value_t = UnitsQuery::default().limit(), value_parser = clap::value_parser!(u32).range(i64::from(UNITS_LIMIT_MIN)..=i64::from(UNITS_LIMIT_MAX)))]
    pub limit: u32,

    /// Project root — the selected workspace node the answer is about.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
}
