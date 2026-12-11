//! Search only a provider independently admitted from the user or site layer.
use super::*;
use crate::commands::{app::global, provider_packages};
pub(super) fn search(
    row: &vibe_core::manifest::RegistrySection,
    query: &str,
    kind: Option<PackageKind>,
    limit: usize,
    offline: bool,
    hits: &mut HashMap<(Option<String>, String, String), HitRow>,
) -> Result<bool> {
    if offline || kind.is_some_and(|k| k != PackageKind::App) {
        return Ok(false);
    }
    let settings = global::settings_root()?;
    let trusted = provider_packages::trusted(&settings)?;
    let Some(r) = trusted.get(&row.name).filter(|r| r.enabled && *r == row) else {
        return Ok(false);
    };
    for h in provider_packages::client(&settings, r)?.search(query, limit, false)? {
        insert_hit_keep_highest(
            hits,
            HitRow {
                kind: "app".into(),
                group: Some(h.group.to_string()),
                name: h.name,
                description: h.description,
                latest_stable: Some(h.version.to_string()),
                score: 1,
                matched_tokens: vec![],
                short_names: vec![],
                registry: r.name.clone(),
                source: "provider",
            },
        )
    }
    Ok(true)
}
