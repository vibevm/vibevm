#![deny(unsafe_code)]
use super::*;
use std::collections::BTreeMap;
/// Merges only add definitions. Preserve all old bytes, inserting missing assignments
/// or filling empty arrays; reject unusual layouts rather than dropping comments.
pub(super) fn preserve(raw: &str, w: &Workspace) -> WtResult<String> {
    type Values = BTreeMap<String, toml::Spanned<toml::Value>>;
    #[derive(Deserialize)]
    struct Fields {
        #[serde(default)]
        lifecycle: Values,
    }
    let fields: Fields = toml::from_str(raw).map_err(|_| invalid("cannot locate lifecycle"))?;
    let roots: Values =
        toml::from_str(raw).map_err(|_| invalid("cannot locate workspace fields"))?;
    let previous: Workspace = toml::from_str(raw).map_err(|_| invalid("invalid old recipe"))?;
    let nl = if raw.contains("\r\n") { "\r\n" } else { "\n" };
    let mut edits = Vec::<(usize, String)>::new();
    let mut added = vec![];
    let values = toml::Value::try_from(w).map_err(|_| invalid("invalid workspace"))?;
    for (name, value) in values["lifecycle"].as_table().unwrap() {
        if value.as_array().is_none_or(Vec::is_empty) {
            continue;
        }
        if let Some(old) = fields.lifecycle.get(name) {
            if old.get_ref() != value {
                edits.push((old.span().start + 1, array_items(value)?))
            }
        } else {
            added.push(format!("{name} = {value}"))
        }
    }
    if !added.is_empty() {
        let header = regex::Regex::new(r"(?m)^\s*\[\s*lifecycle\s*\][^\n]*").unwrap();
        if let Some(m) = header.find(raw) {
            edits.push((m.end(), format!("{nl}{}", added.join(nl))))
        } else if let Some(section) = roots
            .get("lifecycle")
            .filter(|s| raw[s.span()].starts_with('{'))
        {
            edits.push((
                section.span().start + 1,
                format!(
                    "{}{}",
                    added.join(", "),
                    if fields.lifecycle.is_empty() {
                        ""
                    } else {
                        ", "
                    }
                ),
            ))
        } else {
            edits.push((
                0,
                format!("lifecycle.{}{nl}", added.join(&format!("{nl}lifecycle."))),
            ))
        }
    }
    for (key, n) in [
        ("companions", previous.companions.len()),
        ("default_tabs", previous.default_tabs.len()),
    ] {
        let Some(items) = values[key].as_array() else {
            continue;
        };
        if items.len() == n {
            continue;
        }
        let extra = &items[n..];
        if let Some(old) = roots.get(key) {
            let span = old.span();
            if raw[span.clone()].starts_with('[') && !raw[span.clone()].starts_with("[[") {
                let content = array_items(&toml::Value::Array(extra.to_vec()))?;
                let sep = if n == 0 { "" } else { ", " };
                edits.push((span.start + 1, format!("{content}{sep}")));
                continue;
            }
        }
        for item in extra {
            edits.push((
                raw.len(),
                format!(
                    "{nl}[[{key}]]{nl}{}",
                    toml::to_string(item)
                        .map_err(|_| invalid("cannot encode entry"))?
                        .replace('\n', nl)
                ),
            ))
        }
    }
    let mut out = raw.to_owned();
    edits.sort_by_key(|e| e.0);
    for (at, s) in edits.into_iter().rev() {
        out.insert_str(at, &s)
    }
    if toml::from_str::<Workspace>(&out).as_ref().ok() != Some(w) {
        return Err(invalid("cannot preserve this recipe layout"));
    }
    Ok(out)
}
fn array_items(v: &toml::Value) -> WtResult<String> {
    let s = v.to_string();
    Ok(s.strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .ok_or_else(|| invalid("expected array"))?
        .to_owned())
}
