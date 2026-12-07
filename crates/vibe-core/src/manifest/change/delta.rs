//! The native delta document of a change (PROP-080); reading it grants no write.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-DOCUMENT");
mod author;
pub use author::{append_delta_operation, drop_delta_operation};
mod lock;
mod pin;
use super::{ChangeManifest, declarant_path};
pub use lock::{DELTA_LOCK, acquire_delta_lock};
pub use pin::{DeltaPin, DeltaPinPlan, plan_delta_pins};
use std::{collections::BTreeSet, fmt, path::Path};

/// Name of the optional operations document.
/// ```
/// assert_eq!(vibe_core::manifest::change::DELTA_FILE, "delta.toml");
/// ```
pub const DELTA_FILE: &str = "delta.toml";
/// Directory of operation payloads, relative to the change.
/// ```
/// assert_eq!(vibe_core::manifest::change::PAYLOAD_DIR, "payload");
/// ```
pub const PAYLOAD_DIR: &str = "payload";

/// The six changes to an addressed unit.
/// ```
/// use vibe_core::manifest::change::OperationClass;
/// assert_eq!(OperationClass::parse("retext"), Some(OperationClass::Retext));
/// assert_eq!(OperationClass::Move.as_str(), "move");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OperationClass {
    AddDoc,
    Add,
    Replace,
    Retext,
    Remove,
    Rename,
    Move,
}
impl OperationClass {
    /// All classes in declaration order.
    pub const ALL: [Self; 7] = [
        Self::AddDoc,
        Self::Add,
        Self::Replace,
        Self::Retext,
        Self::Remove,
        Self::Rename,
        Self::Move,
    ];
    /// Lowercase spelling in `delta.toml`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AddDoc => "add-doc",
            Self::Add => "add",
            Self::Replace => "replace",
            Self::Retext => "retext",
            Self::Remove => "remove",
            Self::Rename => "rename",
            Self::Move => "move",
        }
    }
    /// Read an exact class spelling.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|class| class.as_str() == text)
    }
}

/// The base state asserted by an operation; an omitted pin makes no assertion.
/// ```
/// use vibe_core::manifest::change::BasePin;
/// assert_eq!(BasePin::Absent.as_wire(), Some("absent"));
/// assert_eq!(BasePin::Unpinned.as_wire(), None);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BasePin {
    Digest(String),
    Absent,
    Unpinned,
}
impl BasePin {
    /// The authored pin, or `None` for an omitted key.
    pub fn as_wire(&self) -> Option<&str> {
        match self {
            Self::Digest(d) => Some(d),
            Self::Absent => Some("absent"),
            Self::Unpinned => None,
        }
    }
}

/// One operation in file order. A payload is a relative path, not its contents.
/// ```
/// use vibe_core::manifest::change::{Operation, OperationClass, BasePin};
/// let op = Operation { id: "op-1".into(), class: OperationClass::Remove,
///     target: "spec://org.fixture/alpha/common/SESSION#OLD".into(),
///     parent: None, base: BasePin::Unpinned, to_key: None,
///     reason: None, heir: None, payload: None };
/// assert!(op.payload.is_none());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Operation {
    pub id: String,
    pub class: OperationClass,
    pub target: String,
    pub parent: Option<String>,
    pub base: BasePin,
    pub to_key: Option<String>,
    pub reason: Option<String>,
    pub heir: Option<String>,
    pub payload: Option<String>,
}

/// Validated operations from the change's native delta document.
/// ```
/// # use std::path::Path;
/// # use vibe_core::manifest::Manifest;
/// # use vibe_core::manifest::change::*;
/// # let text=include_str!(concat!(env!("CARGO_MANIFEST_DIR"),"/../../formats/corpora/change-manifest/e1/valid/representative.toml"));
/// # let node=Manifest::parse_str("[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n").unwrap();
/// # let context=ChangeContext::for_node(&node,".",Some(Path::new("docs/custom-specs"))).unwrap();
/// # let id=ChangeId::parse("chg-0123456789abcdef0123456789abcdef").unwrap();
/// # let directory=context.directory(&id);
/// # let change=ChangeManifest::parse_str(text,&context,&directory).unwrap();
/// let delta = ChangeDelta::parse_str("schema = 1\n", &change).unwrap();
/// assert!(delta.operations().is_empty());
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChangeDelta {
    operations: Vec<Operation>,
}

/// Category of the first validation failure.
/// ```
/// # use std::path::Path;
/// # use vibe_core::manifest::Manifest;
/// # use vibe_core::manifest::change::*;
/// # let text=include_str!(concat!(env!("CARGO_MANIFEST_DIR"),"/../../formats/corpora/change-manifest/e1/valid/representative.toml"));
/// # let node=Manifest::parse_str("[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n").unwrap();
/// # let context=ChangeContext::for_node(&node,".",Some(Path::new("docs/custom-specs"))).unwrap();
/// # let id=ChangeId::parse("chg-0123456789abcdef0123456789abcdef").unwrap();
/// # let directory=context.directory(&id);
/// # let change=ChangeManifest::parse_str(text,&context,&directory).unwrap();
/// let error = ChangeDelta::parse_str("schema = 2\n", &change).unwrap_err();
/// assert_eq!(error.kind, DeltaErrorKind::UnknownEpoch);
/// assert_eq!(error.key, "schema");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeltaErrorKind {
    Syntax,
    UnknownEpoch,
    OperationId,
    DuplicateId,
    Class,
    Field,
    Target,
    Base,
    Payload,
}
impl DeltaErrorKind {
    /// Stable spelling used in diagnostics.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Syntax => "syntax",
            Self::UnknownEpoch => "unknown-epoch",
            Self::OperationId => "operation-id",
            Self::DuplicateId => "duplicate-id",
            Self::Class => "class",
            Self::Field => "field",
            Self::Target => "target",
            Self::Base => "base",
            Self::Payload => "payload",
        }
    }
}
impl fmt::Display for DeltaErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A document or operation refusal, with its offending key.
/// ```
/// # use std::path::Path;
/// # use vibe_core::manifest::Manifest;
/// # use vibe_core::manifest::change::*;
/// # let text=include_str!(concat!(env!("CARGO_MANIFEST_DIR"),"/../../formats/corpora/change-manifest/e1/valid/representative.toml"));
/// # let node=Manifest::parse_str("[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n").unwrap();
/// # let context=ChangeContext::for_node(&node,".",Some(Path::new("docs/custom-specs"))).unwrap();
/// # let id=ChangeId::parse("chg-0123456789abcdef0123456789abcdef").unwrap();
/// # let directory=context.directory(&id);
/// # let change=ChangeManifest::parse_str(text,&context,&directory).unwrap();
/// let error = ChangeDelta::parse_str("schema = 2\n", &change).unwrap_err();
/// assert_eq!(error.kind, DeltaErrorKind::UnknownEpoch);
/// assert_eq!(error.key, "schema");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "violates REQ spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-READ-REFUSALS: {kind} refusal at operation {operation} key {key}: {reason} ; fix: correct that key in delta.toml"
)]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-READ-REFUSALS")]
pub struct DeltaError {
    pub kind: DeltaErrorKind,
    pub operation: String,
    pub key: String,
    pub reason: &'static str,
}

fn refusal(kind: DeltaErrorKind, operation: &str, key: &str, reason: &'static str) -> DeltaError {
    DeltaError {
        kind,
        operation: operation.into(),
        key: key.into(),
        reason,
    }
}

fn unknown<'a>(table: &'a toml::Table, keys: &[&str]) -> Option<&'a str> {
    table
        .keys()
        .map(String::as_str)
        .filter(|key| !keys.contains(key))
        .min()
}

/// Versioned recipe for the identity of a change-scoped delta and its payloads.
/// ```
/// use vibe_core::manifest::change::DELTA_RECIPE;
/// assert_eq!(DELTA_RECIPE, "sha256:vibe-change-delta-v1");
/// ```
pub const DELTA_RECIPE: &str = "sha256:vibe-change-delta-v1";

/// The exact bytes observed for a payload named by an operation.
/// ```
/// use vibe_core::manifest::change::DeltaPayload;
/// let p = DeltaPayload { path: "payload/op-1.xml", bytes: b"ONE" };
/// assert_eq!(p.bytes.len(), 3);
/// ```
#[derive(Debug, Clone, Copy)]
pub struct DeltaPayload<'a> {
    /// Path as spelled in the operation's `payload` field.
    pub path: &'a str,
    /// Caller-supplied bytes; no normalization is performed.
    pub bytes: &'a [u8],
}

/// Identity of the scoped operations and payload bytes, independent of TOML formatting.
/// ```
/// # use std::path::Path;
/// # use vibe_core::manifest::Manifest;
/// # use vibe_core::manifest::change::*;
/// # let text=include_str!(concat!(env!("CARGO_MANIFEST_DIR"),"/../../formats/corpora/change-manifest/e1/valid/representative.toml"));
/// # let node=Manifest::parse_str("[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n").unwrap();
/// # let context=ChangeContext::for_node(&node,".",Some(Path::new("docs/custom-specs"))).unwrap();
/// # let change_id=ChangeId::parse("chg-0123456789abcdef0123456789abcdef").unwrap();
/// # let change=ChangeManifest::parse_str(text,&context,&context.directory(&change_id)).unwrap();
/// let id = ChangeDelta::default().identity(&change, &[]).unwrap();
/// assert_eq!(id.recipe(), DELTA_RECIPE);
/// assert!(id.digest().starts_with("sha256:"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeltaIdentity {
    recipe: &'static str,
    digest: String,
}

impl DeltaIdentity {
    /// Recipe used to frame the inputs.
    pub fn recipe(&self) -> &'static str {
        self.recipe
    }
    /// Lowercase SHA-256 digest, prefixed with `sha256:`.
    pub fn digest(&self) -> &str {
        &self.digest
    }
}

impl ChangeDelta {
    /// Hash operations in ID order with their caller-observed payload bytes.
    /// Missing, extra, and duplicate payload observations are refused before hashing.
    #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-IDENTITY")]
    pub fn identity(
        &self,
        change: &ChangeManifest,
        payloads: &[DeltaPayload<'_>],
    ) -> Result<DeltaIdentity, DeltaError> {
        let mut observed = std::collections::BTreeMap::new();
        let error = |reason| refusal(DeltaErrorKind::Payload, "document", "payload", reason);
        for p in payloads {
            if observed.insert(p.path, p.bytes).is_some() {
                return Err(error("duplicate payload observation"));
            }
        }
        let mut ordered = Vec::with_capacity(self.operations.len());
        for op in &self.operations {
            let bytes = match &op.payload {
                Some(path) => observed
                    .remove(path.as_str())
                    .ok_or_else(|| error("exact payload observation set required"))?,
                None => &[],
            };
            ordered.push((op, bytes));
        }
        if !observed.is_empty() {
            return Err(error("exact payload observation set required"));
        }
        ordered.sort_unstable_by_key(|(op, _)| op.id.as_str());
        let mut hash = super::identity::Framed::new(DELTA_RECIPE);
        hash.field("schema", 1u32.to_be_bytes());
        hash.field("change", change.id().as_str());
        hash.field("coordinate", change.coordinate());
        hash.field("node", change.selected_node());
        hash.count("operations", ordered.len());
        for (op, bytes) in ordered {
            hash.field("id", &op.id);
            hash.field("class", op.class.as_str());
            hash.field("target", &op.target);
            hash.field("parent", op.parent.as_deref().unwrap_or_default());
            hash.field("base", op.base.as_wire().unwrap_or_default());
            hash.field("to_key", op.to_key.as_deref().unwrap_or_default());
            hash.field("reason", op.reason.as_deref().unwrap_or_default());
            hash.field("heir", op.heir.as_deref().unwrap_or_default());
            hash.field("payload", bytes);
        }
        Ok(DeltaIdentity {
            recipe: DELTA_RECIPE,
            digest: hash.finish(),
        })
    }

    /// Read an epoch-1 document without reading its payloads or applying its operations.
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-FIELD-RULES"
    )]
    pub fn parse_str(text: &str, change: &ChangeManifest) -> Result<Self, DeltaError> {
        use DeltaErrorKind::{Field, Syntax, UnknownEpoch};
        let error = |kind, key: &str, reason| refusal(kind, "document", key, reason);
        let root = toml::from_str::<toml::Table>(text)
            .map_err(|_| error(Syntax, "document", "not a TOML document"))?;
        if let Some(key) = unknown(&root, &["schema", "operation"]) {
            return Err(error(Field, key, "unknown key"));
        }
        let epoch = root
            .get("schema")
            .ok_or_else(|| error(Syntax, "schema", "missing integer schema"))?
            .as_integer()
            .ok_or_else(|| error(Syntax, "schema", "schema is not an integer"))?;
        if epoch != 1 {
            return Err(error(UnknownEpoch, "schema", "unsupported delta epoch"));
        }
        let Some(value) = root.get("operation") else {
            return Ok(Self::default());
        };
        const NOT_TABLES: &str = "operation is not an array of tables";
        let array = value
            .as_array()
            .ok_or_else(|| error(Syntax, "operation", NOT_TABLES))?;
        let tables = array
            .iter()
            .enumerate()
            .map(|(i, v)| {
                v.as_table()
                    .ok_or_else(|| refusal(Syntax, &format!("#{}", i + 1), "operation", NOT_TABLES))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut ids = BTreeSet::new();
        let mut payloads = BTreeSet::new();
        let operations = tables
            .into_iter()
            .enumerate()
            .map(|(i, table)| {
                read_operation(table, i + 1, change.coordinate(), &mut ids, &mut payloads)
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { operations })
    }

    /// Operations in their original file order.
    pub fn operations(&self) -> &[Operation] {
        &self.operations
    }
}

fn slug(s: &str, max: usize) -> bool {
    (1..=max).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-TARGET-FORM"
)]
fn unit_address(value: &str) -> Option<(String, String, Option<String>)> {
    let address = value.strip_prefix("spec://")?;
    if address.contains(char::is_whitespace) || address.contains(['%', '?', '@', '~']) {
        return None;
    }
    let (path, id) = match address.split_once('#') {
        None => (address, None),
        Some((path, id)) => {
            let mut bytes = id.bytes();
            if !bytes.next()?.is_ascii_alphabetic()
                || !bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            {
                return None;
            }
            (path, Some(id.to_owned()))
        }
    };
    let (group, tail) = path.split_once('/')?;
    let (name, doc) = tail.split_once('/')?;
    if !group.contains('.') || name.is_empty() || doc.split('/').any(str::is_empty) {
        return None;
    }
    declarant_path(Path::new(doc)).ok()?;
    Some((format!("{group}/{name}"), doc.into(), id))
}

fn read_operation<'a>(
    table: &'a toml::Table,
    position: usize,
    coordinate: &str,
    ids: &mut BTreeSet<&'a str>,
    payloads: &mut BTreeSet<&'a str>,
) -> Result<Operation, DeltaError> {
    use DeltaErrorKind as E;
    let get = |key: &str| table.get(key).and_then(toml::Value::as_str);
    let ordinal = format!("#{position}");
    let name = get("id").unwrap_or(&ordinal);
    let error = |kind, key: &str, reason| refusal(kind, name, key, reason);
    let required = |key| get(key).ok_or_else(|| error(E::Field, key, "missing required key"));
    const KEYS: &[&str] = &[
        "id", "class", "target", "parent", "base", "to_key", "reason", "heir", "payload",
    ];
    if let Some(key) = unknown(table, KEYS) {
        return Err(error(E::Field, key, "unknown key"));
    }
    for key in KEYS {
        if table.contains_key(*key) && get(key).is_none() {
            return Err(error(E::Syntax, key, "value is not a string"));
        }
    }
    let id = required("id")?;
    if !id.strip_prefix("op-").is_some_and(|s| slug(s, 40)) {
        return Err(error(
            E::OperationId,
            "id",
            "operation id must match op-[a-z0-9-]{1,40}",
        ));
    }
    if !ids.insert(id) {
        return Err(error(E::DuplicateId, "id", "two operations have this id"));
    }
    let class = OperationClass::parse(required("class")?)
        .ok_or_else(|| error(E::Class, "class", "unknown operation class"))?;
    let target = required("target")?;
    use OperationClass::*;
    let needs_parent = matches!(class, Add | Move);
    let needs_payload = matches!(class, AddDoc | Add | Replace | Retext);
    for (key, needed) in [
        ("parent", needs_parent),
        ("to_key", class == Rename),
        ("payload", needs_payload),
    ] {
        if needed {
            required(key)?;
        }
    }
    for (key, allowed) in [
        ("parent", needs_parent),
        ("to_key", class == Rename),
        ("reason", class == Remove),
        ("heir", class == Remove),
        ("payload", needs_payload),
    ] {
        if !allowed && get(key).is_some() {
            return Err(error(E::Field, key, "key refused for this class"));
        }
    }
    let address_error = |key| error(E::Target, key, "address breaks the target form");
    let (_, document, _) = unit_address(target)
        .filter(|(owner, _, id)| owner == coordinate && (id.is_none() == (class == AddDoc)))
        .ok_or_else(|| address_error("target"))?;
    if let Some(parent) = get("parent") {
        let (_, parent_doc, _) = unit_address(parent)
            .filter(|(owner, _, _)| owner == coordinate)
            .ok_or_else(|| address_error("parent"))?;
        if parent_doc != document {
            return Err(error(
                E::Target,
                "parent",
                "parent is in another document than target",
            ));
        }
    }
    if let Some(heir) = get("heir")
        && !unit_address(heir).is_some_and(|(_, _, id)| id.is_some())
    {
        return Err(address_error("heir"));
    }
    if let Some(key) = get("to_key")
        && (key.is_empty() || key.trim() != key || key.contains(char::is_control))
    {
        return Err(error(
            E::Field,
            "to_key",
            "to_key must be non-empty text without control characters or surrounding whitespace",
        ));
    }
    if let Some(reason) = get("reason")
        && (reason.is_empty() || reason.contains(char::is_control))
    {
        return Err(error(
            E::Field,
            "reason",
            "reason must be non-empty text without control characters",
        ));
    }
    let base = match get("base") {
        None => BasePin::Unpinned,
        Some("absent") if matches!(class, Add | AddDoc) => BasePin::Absent,
        Some(pin)
            if !matches!(class, Add | AddDoc)
                && pin.strip_prefix("sha256:").is_some_and(|s| {
                    s.len() == 64
                        && s.bytes()
                            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                }) =>
        {
            BasePin::Digest(pin.into())
        }
        Some(_) => {
            return Err(error(
                E::Base,
                "base",
                "pin has the wrong form for this class",
            ));
        }
    };
    if let Some(payload) = get("payload") {
        if !payload
            .strip_prefix("payload/")
            .and_then(|p| p.strip_suffix(".xml"))
            .is_some_and(|s| slug(s, 60))
        {
            return Err(error(
                E::Payload,
                "payload",
                "payload path must be payload/<name>.xml",
            ));
        }
        if !payloads.insert(payload) {
            return Err(error(
                E::Payload,
                "payload",
                "two operations name one payload file",
            ));
        }
    }
    Ok(Operation {
        id: id.into(),
        class,
        target: target.into(),
        parent: get("parent").map(str::to_owned),
        base,
        to_key: get("to_key").map(str::to_owned),
        reason: get("reason").map(str::to_owned),
        heir: get("heir").map(str::to_owned),
        payload: get("payload").map(str::to_owned),
    })
}
