//! The closure record of a fully applied change (PROP-080 section 7); derived, never an input.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD");
use serde::Deserialize;

/// Name of the derived record in the change directory.
/// ```
/// assert_eq!(vibe_core::manifest::change::CLOSURE_FILE, "closure.toml");
/// ```
pub const CLOSURE_FILE: &str = "closure.toml";

/// One operation's target and optional base and result in a closure record.
/// ```
/// use vibe_core::manifest::change::{ClosureOperation, ClosureRecord};
/// let operations: Vec<ClosureOperation> = vec![];
/// let record = ClosureRecord { change: "chg-0123456789abcdef0123456789abcdef".into(),
///     delta_identity: format!("sha256:{}", "d".repeat(64)), operations };
/// assert_eq!(record.render(), format!("schema = 1\nchange = \"chg-0123456789abcdef0123456789abcdef\"\ndelta_identity = \"sha256:{}\"\n", "d".repeat(64)));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosureOperation {
    pub id: String,
    pub target: String,
    pub base: Option<String>,
    pub result: Option<String>,
}

/// Derived record of a change and the operations it closed.
/// ```
/// use vibe_core::manifest::change::ClosureRecord;
/// let record = ClosureRecord { change: "chg-0123456789abcdef0123456789abcdef".into(),
///     delta_identity: format!("sha256:{}", "d".repeat(64)), operations: vec![] };
/// assert_eq!(record.render(), format!("schema = 1\nchange = \"chg-0123456789abcdef0123456789abcdef\"\ndelta_identity = \"sha256:{}\"\n", "d".repeat(64)));
/// assert_eq!(ClosureRecord::parse_str(&record.render()).unwrap(), record);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosureRecord {
    pub change: String,
    pub delta_identity: String,
    pub operations: Vec<ClosureOperation>,
}

/// A document-shape or field error, with the key that needs correction.
/// ```
/// use vibe_core::manifest::change::ClosureRecord;
/// assert_eq!(ClosureRecord::parse_str("schema = 2\nchange = \"x\"\ndelta_identity = \"x\"\n").unwrap_err().key, "schema");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "violates REQ spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD: closure.toml key {key}: {reason} ; fix: run vibe change close again to rewrite it"
)]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD")]
pub struct ClosureError {
    pub key: String,
    pub reason: &'static str,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    schema: u32,
    change: String,
    delta_identity: String,
    #[serde(default)]
    operation: Vec<OperationRow>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OperationRow {
    id: String,
    target: String,
    base: Option<String>,
    result: Option<String>,
}

fn digest(value: &str) -> bool {
    value.strip_prefix("sha256:").is_some_and(|v| {
        v.len() == 64
            && v.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

fn string_line(text: &mut String, key: &str, value: &str) {
    text.push_str(key);
    text.push_str(" = ");
    text.push_str(&toml::Value::String(value.to_owned()).to_string());
    text.push('\n');
}

impl ClosureRecord {
    /// Render epoch-1 TOML in operation ID order without changing the in-memory order.
    #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD")]
    pub fn render(&self) -> String {
        let mut text = String::from("schema = 1\n");
        string_line(&mut text, "change", &self.change);
        string_line(&mut text, "delta_identity", &self.delta_identity);
        let mut ops = self.operations.iter().collect::<Vec<_>>();
        ops.sort_by_key(|op| &op.id);
        for op in ops {
            text.push_str("\n[[operation]]\n");
            string_line(&mut text, "id", &op.id);
            string_line(&mut text, "target", &op.target);
            if let Some(base) = &op.base {
                string_line(&mut text, "base", base);
            }
            if let Some(result) = &op.result {
                string_line(&mut text, "result", result);
            }
        }
        text
    }

    /// Read epoch-1 TOML, validating its closed shape and pins without reordering operations.
    pub fn parse_str(text: &str) -> Result<Self, ClosureError> {
        let error = |key: &str, reason| ClosureError {
            key: key.into(),
            reason,
        };
        let doc: Document = toml::from_str(text)
            .map_err(|_| error("document", "not a closure document of the known shape"))?;
        if doc.schema != 1 {
            return Err(error("schema", "unsupported closure epoch"));
        }
        if !digest(&doc.delta_identity) {
            return Err(error(
                "delta_identity",
                "identity must be sha256: followed by 64 lowercase hexadecimal digits",
            ));
        }
        let mut operations = Vec::with_capacity(doc.operation.len());
        for op in doc.operation {
            if op
                .base
                .as_deref()
                .is_some_and(|pin| pin != "absent" && !digest(pin))
            {
                return Err(error("base", "pin has the wrong form"));
            }
            if op.result.as_deref().is_some_and(|pin| !digest(pin)) {
                return Err(error("result", "result must be a digest"));
            }
            operations.push(ClosureOperation {
                id: op.id,
                target: op.target,
                base: op.base,
                result: op.result,
            });
        }
        Ok(Self {
            change: doc.change,
            delta_identity: doc.delta_identity,
            operations,
        })
    }
}
