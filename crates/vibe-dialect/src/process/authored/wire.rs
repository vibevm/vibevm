specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-SCHEMA");

use super::ProcessFileError;
use toml_edit::{Item, TableLike, Value};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Stage {
    Syntax,
    Epoch,
    Unknown,
    Duplicate,
    Pattern,
    Gate,
    Reference,
}
use Stage::*;

impl Stage {
    fn code(self) -> &'static str {
        match self {
            Syntax => "syntax",
            Epoch => "unknown-epoch",
            Unknown => "unknown-field",
            Duplicate => "duplicate-id",
            Pattern => "bad-pattern",
            Gate => "bad-gate",
            Reference => "dangling-reference",
        }
    }
}

#[derive(Default)]
pub(super) struct Complaints(Option<((Stage, usize, usize), String)>);

impl Complaints {
    pub(super) fn finish(self) -> Result<(), ProcessFileError> {
        match self.0 {
            Some(((stage, _, _), field)) => Err(ProcessFileError {
                code: stage.code(),
                field,
            }),
            None => Ok(()),
        }
    }
}

pub(super) const ROOT: &[&str] = &["schema", "name", "artifact", "gate"];
pub(super) const ART: &[&str] = &["id", "patterns", "role", "needs"];
pub(super) const GATE: &[&str] = &["id", "kind", "artifact", "pattern"];

pub(super) struct Row<'a> {
    pub table: &'a dyn TableLike,
    pub fields: &'static [&'static str],
    prefix: String,
    start: usize,
}
impl<'a> Row<'a> {
    pub fn root(table: &'a dyn TableLike) -> Self {
        Self {
            table,
            fields: ROOT,
            prefix: String::new(),
            start: 0,
        }
    }
    pub fn fault(&self, errors: &mut Complaints, stage: Stage, key: &str) {
        let offset = self
            .table
            .key(key)
            .and_then(|k| k.span())
            .map_or(self.start, |s| s.start);
        let position = self
            .fields
            .iter()
            .position(|&k| k == key)
            .unwrap_or(usize::MAX);
        let rank = (stage, offset, position);
        if errors.0.as_ref().is_none_or(|(best, _)| rank < *best) {
            errors.0 = Some((rank, format!("{}{key}", self.prefix)));
        }
    }
    pub fn text(&self, key: &str) -> Option<&'a str> {
        self.table.get(key)?.as_str()
    }
    pub fn strings(&self, key: &str) -> impl Iterator<Item = &'a str> {
        self.table
            .get(key)
            .and_then(Item::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
    }
    pub fn check_fields(&self, errors: &mut Complaints) {
        for (k, item) in self.table.iter() {
            let kind = self.text("kind");
            if !self.fields.contains(&k)
                || (self.fields == GATE
                    && match k {
                        "artifact" => kind != Some("non-empty-artifact"),
                        "pattern" => kind != Some("review-recorded"),
                        _ => false,
                    })
            {
                self.fault(errors, if self.fields == GATE { Gate } else { Unknown }, k);
                continue;
            }
            let valid = match k {
                "schema" => item.is_integer(),
                "artifact" | "gate" if self.fields == ROOT => continue, // checked by rows
                "patterns" | "needs" => {
                    item.as_array().is_some_and(|a| a.iter().all(Value::is_str))
                }
                "id" => item.as_str().is_some_and(|s| {
                    (1..=64).contains(&s.len())
                        && s.bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                }),
                _ => item.is_str(),
            };
            if !valid {
                self.fault(errors, Syntax, k);
            }
        }
        if self.fields != ROOT && !self.table.contains_key("id") {
            self.fault(errors, Syntax, "id");
        }
    }
    pub fn rows(
        &self,
        key: &str,
        fields: &'static [&'static str],
        errors: &mut Complaints,
    ) -> Vec<Self> {
        let mut rows = Vec::new();
        let mut add = |i, table, span: Option<std::ops::Range<usize>>| {
            rows.push(Self {
                prefix: format!("{key}[{i}]."),
                start: span.map_or(0, |s| s.start),
                table,
                fields,
            })
        };
        match self.table.get(key) {
            Some(Item::ArrayOfTables(a)) => {
                for (i, t) in a.iter().enumerate() {
                    add(i, t, t.span());
                }
            }
            Some(Item::Value(Value::Array(a))) => {
                for (i, v) in a.iter().enumerate() {
                    if let Some(t) = v.as_inline_table() {
                        add(i, t, v.span());
                    } else {
                        self.fault(errors, Syntax, key);
                    }
                }
            }
            None if key == "gate" => (),
            _ => self.fault(errors, Syntax, key),
        }
        if key == "artifact" && rows.is_empty() {
            self.fault(errors, Syntax, key);
        }
        rows
    }
}
