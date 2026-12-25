specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-settings/PROP-040#resolver");

use super::Origin;
use crate::schema::Schema;

// Remove the entire restricted subtree before merge, including from inspect().
pub(super) fn filter(
    layer: &mut toml::Table,
    origin: Origin,
    schema: &Schema,
    trusted: bool,
    diagnostics: &mut Vec<String>,
) {
    for path in schema.keys() {
        let Some(meta) = schema.get(path) else {
            continue;
        };
        let reason = if path == "vibemux.trusted_repos" {
            "L1 only"
        } else if origin == Origin::L2 && meta.restricted && !trusted {
            "restricted in untrusted repository"
        } else {
            continue;
        };
        let mut parts = path.split('.');
        let Some(key) = parts.next_back() else {
            continue;
        };
        if let Some(parent) = parts.try_fold(&mut *layer, |table, part| {
            table.get_mut(part)?.as_table_mut()
        }) && parent.remove(key).is_some()
        {
            diagnostics.push(format!("ignored {origin} {path}: {reason}"));
        }
    }
}
// ── read-path helpers (private; pure, no env, no panic) ─────────────────────

/// Materialise the built-in defaults layer from the schema's `KeyMeta.default`
/// (PROP-040 §2 `#precedence-law` — defaults are the lowest layer). Keys with
/// no default contribute nothing.
pub(super) fn defaults_from_schema(schema: &Schema) -> toml::Table {
    let mut out = toml::Table::new();
    for path in schema.keys() {
        // `schema.keys()` yields borrowed paths; `get` resolves each back to
        // its `KeyMeta`. Filter to keys that actually declare a default.
        if let Some(meta) = schema.get(path)
            && let Some(default) = &meta.default
        {
            set_dotted(&mut out, path, default.clone());
        }
    }
    out
}

/// Look up a dotted path in a TOML table, walking nested tables. Returns the
/// value at the path (leaf or intermediate table). `None` when any segment is
/// absent or an intermediate segment is not a table.
pub(super) fn lookup_dotted<'a>(table: &'a toml::Table, path: &str) -> Option<&'a toml::Value> {
    if path.is_empty() {
        return None;
    }
    let mut segments = path.split('.');
    let last = segments.next_back()?;
    let mut current = table;
    for seg in segments {
        current = current.get(seg)?.as_table()?;
    }
    current.get(last)
}

/// Insert `value` at a dotted path in a TOML table, creating intermediate
/// tables as needed. Silently no-ops on a kind conflict at an intermediate
/// segment (defaults should not collide; if they do, the later one loses).
pub(super) fn set_dotted(table: &mut toml::Table, path: &str, value: toml::Value) {
    if path.is_empty() {
        return;
    }
    let mut segments = path.split('.').peekable();
    let mut current = table;
    while let Some(seg) = segments.next() {
        if segments.peek().is_none() {
            // Leaf — a defaults entry is declared once per path; insert.
            current.insert(seg.to_owned(), value);
            return;
        }
        // Intermediate — descend, creating an empty table when missing.
        let entry = current
            .entry(seg.to_owned())
            .or_insert_with(|| toml::Value::Table(toml::Table::new()));
        match entry {
            toml::Value::Table(t) => current = t,
            // Prior default at this segment is a non-table; cannot descend.
            _ => return,
        }
    }
}
