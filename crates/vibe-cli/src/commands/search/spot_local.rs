//! Search adapters for Spot META and filesystem registry layouts.
use super::*;
use vibe_core::manifest::{RegistrySection, RegistryType};

pub(super) fn spot(
    reg: &RegistrySection,
    query: &str,
    kind: Option<PackageKind>,
    limit: usize,
    offline: bool,
) -> Result<Vec<HitRow>> {
    // META does not carry the manifest's PackageKind. Never invent one or fetch an archive to find it.
    let settings = crate::commands::secrets::admitted_settings()?;
    let entries =
        crate::commands::tg_spot::search::hits(&settings, reg, query, offline).map_err(|_| {
            anyhow::anyhow!(
                "verified Spot index unavailable; check the account, connection or cache"
            )
        })?;
    if kind.is_some() {
        return Ok(vec![]);
    }
    let mut latest = BTreeMap::new();
    for h in entries {
        let key = (h.group.clone(), h.name.clone());
        let rank = (h.version.pre.is_empty(), h.version.clone());
        if latest.get(&key).is_none_or(|(other, _)| rank > *other) {
            latest.insert(key, (rank, h));
        }
    }
    Ok(latest
        .into_values()
        .take(limit)
        .map(|(_, h)| HitRow {
            kind: "unknown".into(),
            group: Some(h.group),
            name: h.name,
            latest_stable: h.version.pre.is_empty().then(|| h.version.to_string()),
            score: 1,
            matched_tokens: vec![query.to_owned()],
            description: h.description,
            short_names: vec![],
            registry: h.repo,
            source: "spot",
        })
        .collect())
}
/// A bare directory is inferred as Git by general resolution. Search its layout locally
/// unless a Git type or HTTP index was explicitly selected.
pub(super) fn implicit_directory(reg: &RegistrySection, project: &Path) -> Option<RegistrySection> {
    if reg.r#type.is_some()
        || !vibe_core::url_is_local(&reg.url)
        || matches!(
            resolve_index_url(reg),
            IndexUrlResolution::Url {
                source: IndexUrlSource::Env | IndexUrlSource::ManifestKey,
                ..
            }
        )
    {
        return None;
    }
    let root = project.join(vibe_registry::localdir_path(&reg.url).ok()?);
    if !root.is_dir()
        || root.join(".git").exists()
        || (root.join("HEAD").is_file() && root.join("objects").is_dir())
    {
        return None;
    }
    let mut local = reg.clone();
    local.r#type = Some(RegistryType::Localdir);
    local.url = root.to_str()?.into();
    Some(local)
}
/// Preserve the index's ranked keyword/capability hits; add local substring matches
/// (including group) using only versions that the schema admits.
pub(super) fn supplement_local(
    hits: &mut Vec<SearchHit>,
    index: &vibe_index::index::Index,
    query: &str,
    kind: Option<PackageKind>,
    limit: usize,
) {
    let q = query.trim().to_lowercase();
    let existing: BTreeSet<_> = hits
        .iter()
        .map(|h| (h.group.clone(), h.name.clone()))
        .collect();
    for pkg in index.by_pkgref.values() {
        if hits.len() >= limit {
            break;
        }
        let group = pkg.group.to_string();
        if existing.contains(&(Some(group.clone()), pkg.name.clone())) {
            continue;
        }
        use vibe_index::index::quarantine::usable_versions;
        let Some(v) = usable_versions(pkg)
            .rev()
            .find(|v| v.version.pre.is_empty())
            .or_else(|| usable_versions(pkg).next_back())
        else {
            continue;
        };
        let Ok(k) = v.kind.to_string().parse::<PackageKind>() else {
            continue;
        };
        if kind.is_some_and(|want| want != k)
            || ![
                group.as_str(),
                pkg.name.as_str(),
                v.description.as_deref().unwrap_or_default(),
            ]
            .iter()
            .any(|field| field.to_lowercase().contains(&q))
        {
            continue;
        }
        hits.push(SearchHit {
            group: Some(group),
            name: pkg.name.clone(),
            description: v.description.clone(),
            kind: k,
            latest_stable: v.version.pre.is_empty().then(|| v.version.clone()),
            score: 1,
            matched_tokens: vec![q.clone()],
        });
    }
}
