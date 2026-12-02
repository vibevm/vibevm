//! The pins file of a dialect change (PROP-082 section 7): vibe-change.toml, written only by vibe change pin; reading it grants no write.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#PINS-FILE");
use super::{BasePin, DELTA_RECIPE, Operation, OperationClass, identity::Framed};
use std::{collections::BTreeSet, fmt};

/// Name of the pins document in a change directory.
/// ```
/// use vibe_core::manifest::change::*;
/// assert_eq!(PINS_FILE, "vibe-change.toml");
/// ```
pub const PINS_FILE: &str = "vibe-change.toml";

/// The recorded base for one capability, operation class, and requirement key.
/// ```
/// use vibe_core::manifest::change::*;
/// let pins = ChangePins::parse_str("schema = 1\nrecipe = \"openspec/2.2#1\"\n\n[[pin]]\ncapability = \"session\"\nclass = \"add\"\nkey = \"Remember me\"\nbase = \"absent\"\n").unwrap();
/// assert_eq!(pins.pins[0].base, BasePin::Absent);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    pub capability: String,
    pub class: OperationClass,
    pub key: String,
    pub base: BasePin,
}

/// The recipe spelling and pins, in the order they appear in the document.
/// ```
/// use vibe_core::manifest::change::*;
/// let pins = ChangePins::parse_str("schema = 1\nrecipe = \"openspec/2.2#1\"\n\n[[pin]]\ncapability = \"session\"\nclass = \"add\"\nkey = \"Remember me\"\nbase = \"absent\"\n").unwrap();
/// assert_eq!(pins.pins[0].base, BasePin::Absent);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangePins {
    pub recipe: String,
    pub pins: Vec<Pin>,
}

/// Category of the first pins-file refusal.
/// ```
/// use vibe_core::manifest::change::*;
/// let error = ChangePins::parse_str("schema = 2\nrecipe = \"x\"\n").unwrap_err();
/// assert_eq!(error.kind, PinsErrorKind::UnknownEpoch);
/// assert_eq!(error.key, "schema");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinsErrorKind {
    Syntax,
    UnknownEpoch,
    Field,
    Class,
    Base,
    Duplicate,
}
impl PinsErrorKind {
    /// Stable spelling used in diagnostic text.
    /// ```
    /// use vibe_core::manifest::change::*;
    /// assert_eq!(PinsErrorKind::UnknownEpoch.as_str(), "unknown-epoch");
    /// ```
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Syntax => "syntax",
            Self::UnknownEpoch => "unknown-epoch",
            Self::Field => "field",
            Self::Class => "class",
            Self::Base => "base",
            Self::Duplicate => "duplicate",
        }
    }
}
impl fmt::Display for PinsErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A refusal identifies the root or one-based pin position and the offending key.
/// ```
/// use vibe_core::manifest::change::*;
/// let error = ChangePins::parse_str("schema = 2\nrecipe = \"x\"\n").unwrap_err();
/// assert_eq!(error.kind, PinsErrorKind::UnknownEpoch);
/// assert_eq!(error.key, "schema");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "violates REQ spec://org.vibevm.core/vibevm/common/PROP-082#PINS-READ-REFUSALS: {kind} refusal at {at} key {key}: {reason} ; fix: correct vibe-change.toml or rewrite it with vibe change pin --refresh"
)]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#PINS-READ-REFUSALS")]
pub struct PinsError {
    pub kind: PinsErrorKind,
    pub at: String,
    pub key: String,
    pub reason: &'static str,
}

fn refusal(kind: PinsErrorKind, at: &str, key: &str, reason: &'static str) -> PinsError {
    PinsError {
        kind,
        at: at.to_owned(),
        key: key.to_owned(),
        reason,
    }
}
fn known_keys(table: &toml::Table, allowed: &[&str], at: &str) -> Result<(), PinsError> {
    if let Some(key) = table
        .keys()
        .map(String::as_str)
        .filter(|key| !allowed.contains(key))
        .min()
    {
        return Err(refusal(PinsErrorKind::Field, at, key, "unknown key"));
    }
    Ok(())
}
fn is_digest(value: &str) -> bool {
    value.strip_prefix("sha256:").is_some_and(|v| {
        v.len() == 64
            && v.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

impl ChangePins {
    /// Read all pins or return the first refusal. The recipe is retained verbatim.
    /// ```
    /// use vibe_core::manifest::change::*;
    /// let doc = ChangePins::parse_str("schema=1\nrecipe='x'\n").unwrap();
    /// assert!(doc.pins.is_empty());
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-082#PINS-READ-REFUSALS"
    )]
    pub fn parse_str(text: &str) -> Result<ChangePins, PinsError> {
        use PinsErrorKind::{Field, Syntax, UnknownEpoch};
        let error = |kind, key: &str, why| refusal(kind, "document", key, why);
        let root = toml::from_str::<toml::Table>(text)
            .map_err(|_| error(Syntax, "document", "not a TOML document"))?;
        known_keys(&root, &["schema", "recipe", "pin"], "document")?;
        let required = |key| {
            root.get(key)
                .ok_or_else(|| error(Field, key, "missing required key"))
        };
        if required("schema")?
            .as_integer()
            .ok_or_else(|| error(Syntax, "schema", "schema is not an integer"))?
            != 1
        {
            return Err(error(UnknownEpoch, "schema", "unsupported pins epoch"));
        }
        let recipe = required("recipe")?
            .as_str()
            .ok_or_else(|| error(Syntax, "recipe", "value is not a string"))?
            .to_owned();
        let mut pins = Vec::new();
        if let Some(value) = root.get("pin") {
            const SHAPE: &str = "pin is not an array of tables";
            let array = value
                .as_array()
                .ok_or_else(|| error(Syntax, "pin", SHAPE))?;
            let tables = array
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    v.as_table()
                        .ok_or_else(|| refusal(Syntax, &format!("pin #{}", i + 1), "pin", SHAPE))
                })
                .collect::<Result<Vec<_>, _>>()?;
            let mut seen = BTreeSet::new();
            for (i, table) in tables.into_iter().enumerate() {
                pins.push(read_pin(table, &format!("pin #{}", i + 1), &mut seen)?);
            }
        }
        Ok(Self { recipe, pins })
    }
}

impl ChangePins {
    /// The canonical text of `vibe-change.toml` (PROP-082 PIN-COMMAND-FOR-OPENSPEC):
    /// `schema`, then `recipe`, then one `[[pin]]` table per pin, sorted by
    /// capability, class and key in byte order, each after one empty line,
    /// with its keys in the order `capability`, `class`, `key`, `base`; LF
    /// line endings and one LF at the end. A pin whose base is `Unpinned`
    /// is not written.
    ///
    /// ```
    /// use vibe_core::manifest::change::*;
    /// let pins = ChangePins {
    ///     recipe: "openspec/2.2#1".into(),
    ///     pins: vec![Pin {
    ///         capability: "session".into(),
    ///         class: OperationClass::Add,
    ///         key: "Remember me".into(),
    ///         base: BasePin::Absent,
    ///     }],
    /// };
    /// assert_eq!(
    ///     pins.render(),
    ///     "schema = 1\nrecipe = \"openspec/2.2#1\"\n\n[[pin]]\ncapability = \"session\"\nclass = \"add\"\nkey = \"Remember me\"\nbase = \"absent\"\n"
    /// );
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-082#PIN-COMMAND-FOR-OPENSPEC"
    )]
    pub fn render(&self) -> String {
        let mut pins: Vec<(&Pin, &str)> = self
            .pins
            .iter()
            .filter_map(|pin| pin.base.as_wire().map(|base| (pin, base)))
            .collect();
        pins.sort_by(|(a, _), (b, _)| {
            (a.capability.as_str(), a.class.as_str(), a.key.as_str()).cmp(&(
                b.capability.as_str(),
                b.class.as_str(),
                b.key.as_str(),
            ))
        });
        let mut text = format!("schema = 1\nrecipe = {}\n", quoted(&self.recipe));
        for (pin, base) in pins {
            text.push_str(&format!(
                "\n[[pin]]\ncapability = {}\nclass = {}\nkey = {}\nbase = {}\n",
                quoted(&pin.capability),
                quoted(pin.class.as_str()),
                quoted(&pin.key),
                quoted(base)
            ));
        }
        text
    }
}

/// A TOML basic string: `\` written as `\\` and `"` written as `\"`.
fn quoted(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

fn read_pin<'a>(
    table: &'a toml::Table,
    at: &str,
    seen: &mut BTreeSet<(&'a str, OperationClass, &'a str)>,
) -> Result<Pin, PinsError> {
    use PinsErrorKind::{Field, Syntax};
    const KEYS: [&str; 4] = ["capability", "class", "key", "base"];
    known_keys(table, &KEYS, at)?;
    let error = |kind, key: &str, reason| refusal(kind, at, key, reason);
    for key in KEYS {
        if !table.contains_key(key) {
            return Err(error(Field, key, "missing required key"));
        }
    }
    let string = |key| {
        table
            .get(key)
            .and_then(toml::Value::as_str)
            .ok_or_else(|| error(Syntax, key, "value is not a string"))
    };
    let capability = string("capability")?;
    let class = string("class")?;
    let key = string("key")?;
    let base = string("base")?;
    use OperationClass::{Add, Remove, Rename, Replace};
    let Some(class @ (Add | Replace | Remove | Rename)) = OperationClass::parse(class) else {
        return Err(error(
            PinsErrorKind::Class,
            "class",
            "class must be add, replace, remove or rename",
        ));
    };
    for (field, value) in [("capability", capability), ("key", key)] {
        if value.is_empty() {
            return Err(error(Field, field, "value is empty"));
        }
    }
    let base = match class {
        Add if base == "absent" => BasePin::Absent,
        Replace | Remove | Rename if is_digest(base) => BasePin::Digest(base.into()),
        _ => {
            return Err(error(
                PinsErrorKind::Base,
                "base",
                "pin has the wrong form for this class",
            ));
        }
    };
    if !seen.insert((capability, class, key)) {
        return Err(error(
            PinsErrorKind::Duplicate,
            "key",
            "two pins have the same capability, class and key",
        ));
    }
    Ok(Pin {
        capability: capability.into(),
        class,
        key: key.into(),
        base,
    })
}

/// One operation of a dialect change and the bytes its identity frames as
/// `payload` (PROP-082 OPENSPEC-DELTA-IDENTITY).
///
/// ```
/// use vibe_core::manifest::change::*;
/// let op = Operation {
///     id: "op-remove-1".into(),
///     class: OperationClass::Remove,
///     target: "spec://org.acme/auth/openspec/session#Legacy_grace".into(),
///     parent: None,
///     base: BasePin::Unpinned,
///     to_key: None,
///     reason: None,
///     heir: None,
///     payload: None,
/// };
/// let item = DialectPayload { operation: &op, payload: b"" };
/// assert!(dialect_delta_identity("retire", "org.acme/auth", ".", &[item]).starts_with("sha256:"));
/// ```
#[derive(Debug, Clone, Copy)]
pub struct DialectPayload<'a> {
    pub operation: &'a Operation,
    pub payload: &'a [u8],
}

/// The delta identity of a dialect change: the recipe `sha256:vibe-change-delta-v1`
/// and the framing of PROP-080 DELTA-IDENTITY with the change name, the
/// coordinate and the node of the selected project, and the operations in
/// ascending byte order of `id`.
///
/// ```
/// use vibe_core::manifest::change::dialect_delta_identity;
/// assert_eq!(
///     dialect_delta_identity("chg-0123456789abcdef0123456789abcdef", "org.fixture/alpha", ".", &[]),
///     "sha256:1f70836e575183563ba96de4ec9925f14eb4be59d98287e07814f2d2ec6f6b70",
/// );
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-082#OPENSPEC-DELTA-IDENTITY"
)]
pub fn dialect_delta_identity(
    change: &str,
    coordinate: &str,
    node: &str,
    operations: &[DialectPayload<'_>],
) -> String {
    let mut framed = Framed::new(DELTA_RECIPE);
    framed.field("schema", 1u32.to_be_bytes());
    framed.field("change", change);
    framed.field("coordinate", coordinate);
    framed.field("node", node);
    framed.count("operations", operations.len());
    let mut sorted: Vec<&DialectPayload<'_>> = operations.iter().collect();
    sorted.sort_by(|a, b| a.operation.id.as_bytes().cmp(b.operation.id.as_bytes()));
    for item in sorted {
        let op = item.operation;
        framed.field("id", &op.id);
        framed.field("class", op.class.as_str());
        framed.field("target", &op.target);
        framed.field("parent", op.parent.as_deref().unwrap_or_default());
        framed.field("base", op.base.as_wire().unwrap_or_default());
        framed.field("to_key", op.to_key.as_deref().unwrap_or_default());
        framed.field("reason", op.reason.as_deref().unwrap_or_default());
        framed.field("heir", op.heir.as_deref().unwrap_or_default());
        framed.field("payload", item.payload);
    }
    framed.finish()
}
