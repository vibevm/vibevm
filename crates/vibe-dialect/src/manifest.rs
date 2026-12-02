//! LOWERED.toml, the manifest of a lowered tree (PROP-081 #LOWERED-MANIFEST): its model, its one byte layout and its strict reader.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST");

use crate::recipe::{Space, UnitOrigin};
use specmark::spec;
use std::fmt::Write as _;
use toml::{Table, Value};

/// The provenance manifest of a lowered tree.
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST-READER")]
pub struct LoweredManifest {
    pub schema: u32,
    pub recipe: String,
    pub converter_recipe: String,
    pub source_directory: String,
    pub documents: Vec<ManifestDocument>,
}

/// One lowered document and its source locations.
#[derive(Debug, Clone, PartialEq, Eq)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST-READER")]
pub struct ManifestDocument {
    pub path: String,
    pub space: Space,
    pub change: Option<String>,
    pub source: String,
    pub source_sha256: String,
    pub output_sha256: String,
    pub units: Vec<UnitOrigin>,
}

/// A syntax or field error in a lowered manifest.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST-READER")]
pub enum ManifestError {
    /// The text is not TOML.
    #[error(
        "LOWERED.toml does not parse: {0}; violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST ; fix: derive the lowered tree again with vibe install or vibe reinstall"
    )]
    Syntax(String),
    /// A key the format does not have, named with its table path.
    #[error(
        "LOWERED.toml has the unknown key `{0}`; violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST ; fix: derive the lowered tree again with vibe install or vibe reinstall"
    )]
    UnknownKey(String),
    /// A required key is absent.
    #[error(
        "LOWERED.toml lacks the key `{0}`; violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST ; fix: derive the lowered tree again with vibe install or vibe reinstall"
    )]
    MissingKey(String),
    /// A key whose value has the wrong type or breaks its rule.
    #[error(
        "LOWERED.toml key `{key}` {reason}; violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST ; fix: derive the lowered tree again with vibe install or vibe reinstall"
    )]
    InvalidValue { key: String, reason: &'static str },
}

fn lower_word(text: &str) -> bool {
    let mut bytes = text.bytes();
    bytes.next().is_some_and(|b| b.is_ascii_lowercase())
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn recipe_id(text: &str) -> bool {
    let Some((dialect, rest)) = text.split_once('/') else {
        return false;
    };
    let Some((edition, revision)) = rest.split_once('#') else {
        return false;
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    lower_word(dialect)
        && edition.split('.').all(digits)
        && digits(revision)
        && !revision.starts_with('0')
}

fn is_sha256(text: &str) -> bool {
    text.strip_prefix("sha256:").is_some_and(|s| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

/// A table and the prefix used to locate its fields in diagnostics.
struct Fields<'a> {
    table: &'a Table,
    prefix: &'static str,
}

impl<'a> Fields<'a> {
    fn check(&self, allowed: &[&str]) -> Result<(), ManifestError> {
        if let Some(key) = self.table.keys().find(|k| !allowed.contains(&k.as_str())) {
            return Err(ManifestError::UnknownKey(format!("{}{key}", self.prefix)));
        }
        Ok(())
    }

    fn invalid(&self, key: &str, reason: &'static str) -> ManifestError {
        ManifestError::InvalidValue {
            key: format!("{}{key}", self.prefix),
            reason,
        }
    }

    fn required(&self, key: &str) -> Result<&'a Value, ManifestError> {
        self.table
            .get(key)
            .ok_or_else(|| ManifestError::MissingKey(format!("{}{key}", self.prefix)))
    }

    fn string(&self, key: &str) -> Result<&'a str, ManifestError> {
        self.required(key)?
            .as_str()
            .ok_or_else(|| self.invalid(key, "must be a string"))
    }

    fn rows<T>(
        &self,
        key: &str,
        parse: fn(&Table) -> Result<T, ManifestError>,
    ) -> Result<Vec<T>, ManifestError> {
        let Some(value) = self.table.get(key) else {
            return Ok(Vec::new());
        };
        let bad_type = || self.invalid(key, "must be an array of tables");
        value
            .as_array()
            .ok_or_else(bad_type)?
            .iter()
            .map(|value| parse(value.as_table().ok_or_else(bad_type)?))
            .collect()
    }

    fn line(&self, key: &str) -> Result<u32, ManifestError> {
        self.required(key)?
            .as_integer()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n > 0)
            .ok_or_else(|| self.invalid(key, "must be an integer from 1 to 4294967295"))
    }

    fn hash(&self, key: &str) -> Result<String, ManifestError> {
        let s = self.string(key)?;
        if !is_sha256(s) {
            return Err(self.invalid(key, "must be `sha256:` and 64 lowercase hexadecimal digits"));
        }
        Ok(s.to_owned())
    }
}

fn document(table: &Table) -> Result<ManifestDocument, ManifestError> {
    let fields = Fields {
        table,
        prefix: "document.",
    };
    fields.check(&[
        "path",
        "space",
        "change",
        "source",
        "source_sha256",
        "output_sha256",
        "unit",
    ])?;
    let path = fields.string("path")?.to_owned();
    let space = match fields.string("space")? {
        "baseline" => Space::Baseline,
        "change" => Space::Change,
        "closed" => Space::Closed,
        _ => return Err(fields.invalid("space", "must be `baseline`, `change` or `closed`")),
    };
    let change = table
        .get("change")
        .map(|_| fields.string("change").map(str::to_owned))
        .transpose()?;
    if change.is_some() != (space != Space::Baseline) {
        return Err(fields.invalid(
            "change",
            "must be present exactly when `space` is `change` or `closed`",
        ));
    }
    Ok(ManifestDocument {
        path,
        space,
        change,
        source: fields.string("source")?.to_owned(),
        source_sha256: fields.hash("source_sha256")?,
        output_sha256: fields.hash("output_sha256")?,
        units: fields.rows("unit", unit)?,
    })
}

fn unit(table: &Table) -> Result<UnitOrigin, ManifestError> {
    let fields = Fields {
        table,
        prefix: "document.unit.",
    };
    fields.check(&["id", "start_line", "end_line", "attrs"])?;
    let id = fields.string("id")?.to_owned();
    let start_line = fields.line("start_line")?;
    let end_line = fields.line("end_line")?;
    if end_line < start_line {
        return Err(fields.invalid("end_line", "must not be below `start_line`"));
    }
    let mut attrs = std::collections::BTreeMap::new();
    if let Some(value) = table.get("attrs") {
        let pairs = value
            .as_table()
            .filter(|t| !t.is_empty())
            .ok_or_else(|| fields.invalid("attrs", "must be a non-empty table"))?;
        for (name, value) in pairs {
            let Some(text) = value
                .as_str()
                .filter(|s| lower_word(name) && !s.is_empty() && !s.chars().any(char::is_control))
            else {
                return Err(fields.invalid("attrs", "must map names matching [a-z][a-z0-9-]* to non-empty text without control characters"));
            };
            attrs.insert(name.clone(), text.to_owned());
        }
    }
    Ok(UnitOrigin {
        id,
        start_line,
        end_line,
        attrs,
    })
}

fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04X}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl LoweredManifest {
    /// Read and validate a schema-1 manifest, regardless of its TOML layout.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST-READER")]
    pub fn parse(text: &str) -> Result<Self, ManifestError> {
        let table = toml::from_str::<Table>(text)
            .map_err(|e| ManifestError::Syntax(e.message().to_owned()))?;
        let fields = Fields {
            table: &table,
            prefix: "",
        };
        fields.check(&[
            "schema",
            "recipe",
            "converter_recipe",
            "source_directory",
            "document",
        ])?;
        if fields.required("schema")?.as_integer() != Some(1) {
            return Err(fields.invalid("schema", "must be the integer 1"));
        }
        let recipe = fields.string("recipe")?;
        if !recipe_id(recipe) {
            return Err(fields.invalid("recipe", "must be a recipe id such as `openspec/2.2#1`"));
        }
        let converter_recipe = fields.string("converter_recipe")?.to_owned();
        let source_directory = fields.string("source_directory")?.to_owned();
        let documents = fields.rows("document", document)?;
        if !documents.windows(2).all(|pair| pair[0].path < pair[1].path) {
            return Err(fields.invalid(
                "document.path",
                "must be sorted in byte order and occur once",
            ));
        }
        Ok(Self {
            schema: 1,
            recipe: recipe.to_owned(),
            converter_recipe,
            source_directory,
            documents,
        })
    }

    /// Write the canonical manifest layout, preserving document and unit order.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST-LAYOUT")]
    pub fn to_toml(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "schema = {}", self.schema);
        let _ = writeln!(out, "recipe = {}", quoted(&self.recipe));
        let _ = writeln!(out, "converter_recipe = {}", quoted(&self.converter_recipe));
        let _ = writeln!(out, "source_directory = {}", quoted(&self.source_directory));
        for doc in &self.documents {
            out.push_str("\n[[document]]\n");
            let _ = writeln!(out, "path = {}", quoted(&doc.path));
            let _ = writeln!(out, "space = {}", quoted(doc.space.as_str()));
            if let Some(name) = &doc.change {
                let _ = writeln!(out, "change = {}", quoted(name));
            }
            let _ = writeln!(out, "source = {}", quoted(&doc.source));
            let _ = writeln!(out, "source_sha256 = {}", quoted(&doc.source_sha256));
            let _ = writeln!(out, "output_sha256 = {}", quoted(&doc.output_sha256));
            for unit in &doc.units {
                out.push_str("\n[[document.unit]]\n");
                let _ = writeln!(out, "id = {}", quoted(&unit.id));
                let _ = writeln!(out, "start_line = {}", unit.start_line);
                let _ = writeln!(out, "end_line = {}", unit.end_line);
                if !unit.attrs.is_empty() {
                    out.push_str("attrs = { ");
                    for (i, (k, v)) in unit.attrs.iter().enumerate() {
                        if i > 0 {
                            out.push_str(", ");
                        }
                        let _ = write!(out, "{k} = {}", quoted(v));
                    }
                    out.push_str(" }\n");
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests;
