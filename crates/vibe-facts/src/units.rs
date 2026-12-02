//! Units of one authored document (PROP-078 §3): every section that has an
//! id, with what the unit model says about it, and the space it lives in.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-DEFINITION");

use progress_core::model::State;
use specmark::spec;
use vibe_core::manifest::change::CHANGES_DIR;
use vibe_specdoc::doc::{Relation, Section, SpecDoc, StatusEl, UnitKind};

/// The file whose presence closes a change directory
/// (PROP-078 ##NATIVE-UNIT-SPACE).
const CLOSURE_FILE: &str = "closure.toml";

/// Where a unit lives (PROP-078 ##UNIT-SPACES).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum UnitSpace {
    Baseline,
    Change,
    Closed,
}

impl UnitSpace {
    /// Every space, in wire order.
    pub const ALL: &'static [UnitSpace] =
        &[UnitSpace::Baseline, UnitSpace::Change, UnitSpace::Closed];

    /// The wire spelling.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-SPACES")]
    pub fn as_str(self) -> &'static str {
        match self {
            UnitSpace::Baseline => "baseline",
            UnitSpace::Change => "change",
            UnitSpace::Closed => "closed",
        }
    }

    /// The space with this wire spelling, or `None`.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-SPACES")]
    pub fn parse(s: &str) -> Option<UnitSpace> {
        UnitSpace::ALL
            .iter()
            .copied()
            .find(|space| space.as_str() == s)
    }
}

/// What a status in state `void` says about the address that carries it:
/// the unit or fact is a tombstone (PROP-079 ##TOMBSTONE-FORM), and `heir`
/// is the full address its status `ref` names (PROP-079 ##TOMBSTONE-RENAME,
/// PROP-078 ##UNITS-REPORT-RELATION-STATE). vibe never follows it on its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tombstone {
    /// The status `ref` as a full address: a `#<id>` ref names `<id>` in the
    /// document of the tombstone's own address; a `spec://` ref is kept as written.
    pub heir: Option<String>,
}

impl Tombstone {
    /// `Some` exactly when `status` is present and its state is `void`;
    /// `address` is the address of the unit or fact that carries `status`.
    #[spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-079#TOMBSTONE-IS-REPORTED-NOT-FOLLOWED"
    )]
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-079#TOMBSTONE-RENAME")]
    pub fn of(status: Option<&StatusEl>, address: &str) -> Option<Tombstone> {
        status
            .filter(|status| status.state == State::Void)
            .map(|status| Tombstone {
                heir: status
                    .r#ref
                    .as_deref()
                    .map(|heir| match heir.strip_prefix('#') {
                        Some(id) => {
                            let document = address
                                .split_once('#')
                                .map_or(address, |(document, _)| document);
                            format!("{document}#{id}")
                        }
                        None => heir.to_string(),
                    }),
            })
    }
}

/// One unit of an authored document: a section that has an id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthoredUnit {
    /// The document's address prefix followed by the section id.
    pub address: String,
    /// The source document, relative to its source root, `/`-separated.
    pub document: String,
    pub kind: Option<UnitKind>,
    pub key: Option<String>,
    pub label: Option<String>,
    /// The address of the nearest enclosing unit that has a kind.
    pub parent: Option<String>,
    /// `Baseline` until the scan assigns the native space.
    pub space: UnitSpace,
    /// `vibe_specdoc::unit_digest` of the section.
    pub digest: String,
    /// The relations the section states, in written order.
    pub relations: Vec<Relation>,
    /// Where the unit was read from when it comes from a dialect file; `None` for a native document.
    pub origin: Option<DialectOrigin>,
    /// `Some` when the section's status state is `void`: the unit is a
    /// tombstone, with the full address of its heir when the status names one.
    pub tombstone: Option<Tombstone>,
}

/// Where a unit read from a dialect file comes from (PROP-078 ##UNITS-REPORT-ORIGIN).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialectOrigin {
    /// The dialect of the row, for example `openspec`.
    pub dialect: String,
    /// The edition of the row, for example `2.2`.
    pub edition: String,
    /// The dialect file, relative to the root of its node (its node path).
    pub file: String,
    /// 1-based, inclusive (PROP-081 #UNIT-ORIGIN).
    pub start_line: u32,
    /// 1-based, inclusive (PROP-081 #UNIT-ORIGIN).
    pub end_line: u32,
}

/// Every unit of `doc` in document order (PROP-078 ##UNIT-DEFINITION),
/// each in space `Baseline`.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-DEFINITION")]
pub fn collect_units(doc: &SpecDoc, address_prefix: &str, document: &str) -> Vec<AuthoredUnit> {
    let mut out = Vec::new();
    for section in &doc.sections {
        collect_section(section, address_prefix, document, None, &mut out);
    }
    out
}

fn collect_section(
    section: &Section,
    prefix: &str,
    document: &str,
    parent: Option<&str>,
    out: &mut Vec<AuthoredUnit>,
) {
    let mut kinded = parent.map(str::to_string);
    if let Some(id) = section.id.as_deref() {
        let address = format!("{prefix}{id}");
        out.push(AuthoredUnit {
            address: address.clone(),
            document: document.to_string(),
            kind: section.kind,
            key: section.key.clone(),
            label: section.label.first().cloned(),
            parent: parent.map(str::to_string),
            space: UnitSpace::Baseline,
            digest: vibe_specdoc::unit_digest(section),
            relations: section.relations.clone(),
            origin: None,
            tombstone: Tombstone::of(section.status.as_ref(), &address),
        });
        if section.kind.is_some() {
            kinded = Some(address);
        }
    }
    for child in &section.sections {
        collect_section(child, prefix, document, kinded.as_deref(), out);
    }
}

/// The space of a unit of the native document at `document` (relative
/// to its source root, `/`-separated): `Change` or `Closed` below
/// `<specs root>/changes/<change>/`, `Baseline` everywhere else
/// (PROP-078 ##NATIVE-UNIT-SPACE). `closure_present` answers whether a
/// file exists at a source-root-relative path.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#NATIVE-UNIT-SPACE")]
pub fn native_unit_space(document: &str, closure_present: impl Fn(&str) -> bool) -> UnitSpace {
    let specs = vibe_core::machine_json_path(&vibe_core::layout::current_specs_root());
    let Some(below) = document
        .strip_prefix(specs.as_str())
        .and_then(|rest| rest.strip_prefix('/'))
    else {
        return UnitSpace::Baseline;
    };
    let mut parts = below.split('/');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(dir), Some(change), Some(_)) if dir == CHANGES_DIR && !change.is_empty() => {
            if closure_present(&format!("{specs}/{CHANGES_DIR}/{change}/{CLOSURE_FILE}")) {
                UnitSpace::Closed
            } else {
                UnitSpace::Change
            }
        }
        _ => UnitSpace::Baseline,
    }
}

/// Give every unit the native space of its document
/// (PROP-078 ##NATIVE-UNIT-SPACE).
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#NATIVE-UNIT-SPACE")]
pub fn assign_native_spaces(units: &mut [AuthoredUnit], closure_present: impl Fn(&str) -> bool) {
    for unit in units {
        unit.space = native_unit_space(&unit.document, &closure_present);
    }
}
