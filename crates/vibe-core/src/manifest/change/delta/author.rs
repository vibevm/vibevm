specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-PAYLOAD-AND-OPID");

use super::{ChangeDelta, ChangeManifest, DeltaError, DeltaErrorKind, Operation, refusal};

impl Operation {
    /// Present delta fields in wire order, shared by authoring and reporting.
    #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-REPORT")]
    pub fn wire_fields(&self) -> impl Iterator<Item = (&'static str, &str)> {
        [
            ("id", Some(self.id.as_str())),
            ("class", Some(self.class.as_str())),
            ("target", Some(self.target.as_str())),
            ("parent", self.parent.as_deref()),
            ("base", self.base.as_wire()),
            ("to_key", self.to_key.as_deref()),
            ("reason", self.reason.as_deref()),
            ("heir", self.heir.as_deref()),
            ("payload", self.payload.as_deref()),
        ]
        .into_iter()
        .filter_map(|(key, value)| Some((key, value?)))
    }
}

/// Insert one operation without reformatting existing tokens, then validate the entire delta.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-PAYLOAD-AND-OPID"
)]
pub fn append_delta_operation(
    before: Option<&str>,
    change: &ChangeManifest,
    op: &Operation,
) -> Result<String, DeltaError> {
    let source = before.unwrap_or("schema = 1\n");
    let syntax = || {
        refusal(
            DeltaErrorKind::Syntax,
            "document",
            "operation",
            "invalid TOML array span",
        )
    };
    let document = toml_edit::Document::parse(source).map_err(|_| syntax())?;
    let mut after = source.to_owned();
    let fields = op
        .wire_fields()
        .map(|(k, v)| format!("{k} = {}", toml_edit::Value::from(v)))
        .collect::<Vec<_>>();
    if let Some(array) = document.get("operation").and_then(|item| item.as_array()) {
        let end = array.span().ok_or_else(syntax)?.end - 1;
        let separator = if array.is_empty() || array.trailing_comma() {
            ""
        } else {
            ", "
        };
        // At the closing bracket every trailing line comment has already ended.
        after.insert_str(end, &format!("{separator}{{ {} }}", fields.join(", ")));
    } else {
        if !source.ends_with('\n') {
            after.push('\n');
        }
        after.push_str("[[operation]]\n");
        after.push_str(&fields.join("\n"));
        if source.ends_with('\n') {
            after.push('\n');
        }
    }
    ChangeDelta::parse_str(&after, change)?;
    Ok(after)
}

/// Remove one operation, retaining the TOML trivia of surviving entries.
pub fn drop_delta_operation(
    before: &str,
    change: &ChangeManifest,
    id: &str,
) -> Result<String, DeltaError> {
    let delta = ChangeDelta::parse_str(before, change)?;
    let err = || {
        refusal(
            DeltaErrorKind::Syntax,
            id,
            "operation",
            "missing operation or invalid TOML array",
        )
    };
    let i = delta
        .operations()
        .iter()
        .position(|op| op.id == id)
        .ok_or_else(err)?;
    let mut doc = before
        .parse::<toml_edit::DocumentMut>()
        .map_err(|_| err())?;
    let entry = doc.get_mut("operation").ok_or_else(err)?;
    if let Some(rows) = entry.as_array_of_tables_mut() {
        rows.remove(i);
    } else if let Some(rows) = entry.as_array_mut() {
        rows.remove(i);
    } else {
        return Err(err());
    }
    let after = doc.to_string();
    ChangeDelta::parse_str(&after, change)?;
    Ok(after)
}
