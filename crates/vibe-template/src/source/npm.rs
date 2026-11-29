use super::*;
use serde_json::Value;
use vibe_core::manifest::channel_name_is_valid;

pub(super) fn parse(doc: &Value, packages: &BTreeMap<String, String>) -> Result<Page, RenderError> {
    let versions = doc["versions"]
        .as_object()
        .ok_or_else(|| RenderError::template("npm document needs a versions object"))?;
    let mut tags = BTreeMap::<&str, BTreeSet<String>>::new();
    if let Some(channels) = doc["dist-tags"].as_object() {
        for (name, target) in channels {
            if channel_name_is_valid(name)
                && let Some(v) = target.as_str()
            {
                tags.entry(v).or_default().insert(name.clone());
            }
        }
    }
    let mut page = Page::default();
    for (raw, v) in versions {
        let mut r = match VersionRecord::plain(raw) {
            Ok(r) => r,
            Err(e) => {
                page.1.push(e.message);
                continue;
            }
        };
        for key in ["tarball", "shasum", "integrity"] {
            if let Some(value) = v["dist"][key].as_str() {
                r.meta.insert(key.into(), Scalar::String(value.into()));
            }
        }
        if !packages.is_empty() {
            r.available_platforms = Some(
                packages
                    .iter()
                    .filter(|(_, pkg)| {
                        ["optionalDependencies", "dependencies"]
                            .iter()
                            .any(|k| v[k].get(pkg.as_str()).is_some())
                    })
                    .map(|(k, _)| k.clone())
                    .collect(),
            );
        }
        r.channels = tags.remove(raw.as_str()).unwrap_or_default();
        page.0.push(r);
    }
    Ok(page)
}
