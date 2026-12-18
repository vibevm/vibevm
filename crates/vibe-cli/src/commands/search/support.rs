//! Search row projection and selected source helpers.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-index/PROP-005#root");
use super::*;

pub(super) fn make_hit_row(hit: &SearchHit, registry: &str) -> HitRow {
    HitRow {
        kind: hit.kind.to_string(),
        group: hit.group.clone(),
        name: hit.name.clone(),
        latest_stable: hit.latest_stable.as_ref().map(|v| v.to_string()),
        score: hit.score,
        matched_tokens: hit.matched_tokens.clone(),
        description: hit.description.clone(),
        // Stamped in one pass once every registry has answered, so a
        // row kept from one registry still names a spelling another
        // issued for the same package.
        short_names: Vec::new(),
        registry: registry.to_string(),
        source: "index",
    }
}

pub(super) fn make_full_scan_hit_row(hit: &FullScanHit, registry: &str) -> HitRow {
    HitRow {
        kind: hit.kind.to_string(),
        group: None,
        name: hit.name.clone(),
        // Full-scan reads HEAD, not the latest tag — so what we
        // report is the manifest's declared version. Operators see
        // it under `latest_stable` for shape parity with the index
        // path; the underlying semver is still correct.
        latest_stable: Some(hit.version.to_string()),
        score: hit.score,
        matched_tokens: hit.matched_tokens.clone(),
        description: hit.description.clone(),
        short_names: Vec::new(),
        registry: registry.to_string(),
        source: "full-scan",
    }
}

/// Fold one registry's alias rows into the name → issued-spellings map
/// the report stamps its rows from.
///
/// The key is the TARGET's package name, because a search hit carries
/// `(kind, name)` and no group (`vibe_registry::SearchHit`): the mark
/// says "this name has an issued short spelling in some consulted
/// registry", which is the question an operator reading a hit list is
/// asking, and the resolution that follows is still the one authority
/// on what the spelling reaches.
pub(super) fn collect_issued(
    issued: &mut BTreeMap<String, BTreeSet<String>>,
    rows: impl IntoIterator<Item = (String, vibe_registry::short_name::AliasTarget)>,
) {
    for (alias, target) in rows {
        issued.entry(target.name).or_default().insert(alias);
    }
}

/// Stamp each row with the short names issued for the package it names.
pub(super) fn stamp_issued(rows: &mut [HitRow], issued: &BTreeMap<String, BTreeSet<String>>) {
    for row in rows {
        if let Some(names) = issued.get(&row.name) {
            row.short_names = names.iter().cloned().collect();
        }
    }
}

pub(super) fn insert_hit_keep_highest(
    by_pkg: &mut HashMap<(Option<String>, String, String), HitRow>,
    row: HitRow,
) {
    let key = (row.group.clone(), row.kind.clone(), row.name.clone());
    match by_pkg.get_mut(&key) {
        Some(existing) => {
            if row.score > existing.score {
                *existing = row;
            }
        }
        None => {
            by_pkg.insert(key, row);
        }
    }
}

pub(super) fn run_full_scan_for_registry(
    query: &str,
    kind_filter: Option<PackageKind>,
    reg: &vibe_core::manifest::RegistrySection,
    api_base: &str,
    operation: &vibe_package_source::SourceOperation,
) -> Result<Vec<FullScanHit>> {
    let Some(org) = search_full_scan::detect_github_org(&reg.url) else {
        bail!(
            "host of `{}` is not `github.com` (only GitHub orgs supported by --full-scan v0)",
            reg.url
        );
    };
    let token = vibe_publish::token::load_token_for_host("github.com")
        .ok()
        .map(|t| t.value().to_string());
    let token_ref = token.as_deref();
    let query_tokens = query::tokenise_query(query);
    if query_tokens.is_empty() {
        bail!("query has no searchable tokens after stopword filtering");
    }
    let result = match operation.http_admission()? {
        Some(binding) => search_full_scan::full_scan_github_org_with_admission(
            &org,
            api_base,
            token_ref,
            &query_tokens,
            kind_filter,
            binding,
        ),
        None => search_full_scan::full_scan_github_org(
            &org,
            api_base,
            token_ref,
            &query_tokens,
            kind_filter,
        ),
    };
    match result {
        Err(search_full_scan::FullScanError::ContactRefused(reason)) => Err(reason.into()),
        other => other.map_err(Into::into),
    }
}

pub(super) fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

/// The directory a search runs from. It need not be a project: outside one
/// the machine layers (`~/.vibe/registry.toml` and the applied site profile)
/// are the registries searched (PROP-002 `#registry-layers`).
pub(super) fn resolve_project_root(path: &Path) -> Result<std::path::PathBuf> {
    let canonical = path
        .canonicalize()
        .with_context(|| format!("canonicalizing `{}`", path.display()))?;
    Ok(crate::commands::init::strip_unc_public(canonical))
}

/// The project manifest, or an empty one outside a project, so the
/// project layer simply contributes no registries.
pub(super) fn load_project_manifest(root: &Path) -> Result<Manifest> {
    let path = root.join(Manifest::FILENAME);
    if !path.exists() {
        return Ok(Manifest::default());
    }
    Ok(Manifest::read(&path)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grouped_hit_survives_mapping() {
        let hit = SearchHit {
            kind: PackageKind::Flow,
            group: Some("org.vibevm".into()),
            name: "wal".into(),
            latest_stable: Some("0.1.0".parse().unwrap()),
            score: 3,
            matched_tokens: vec!["wal".into()],
            description: Some("Write-ahead log".into()),
        };
        let row = make_hit_row(&hit, "corp");
        assert_eq!(row.group.as_deref(), Some("org.vibevm"));
        let mut expected = serde_json::json!({
            "kind": "flow",
            "group": "org.vibevm",
            "name": "wal",
            "latest_stable": "0.1.0",
            "score": 3,
            "matched_tokens": ["wal"],
            "description": "Write-ahead log",
            "short_names": [],
            "registry": "corp",
            "source": "index"
        });
        assert_eq!(serde_json::to_value(&row).unwrap(), expected);

        let provider = HitRow {
            source: "provider",
            ..row
        };
        expected["source"] = "provider".into();
        assert_eq!(serde_json::to_value(provider).unwrap(), expected);

        let ungrouped = make_hit_row(&SearchHit { group: None, ..hit }, "corp");
        expected["source"] = "index".into();
        expected.as_object_mut().unwrap().remove("group");
        assert_eq!(serde_json::to_value(ungrouped).unwrap(), expected);
    }
}

pub(super) fn render_result(ctx: &output::Context, report: &SearchReport) -> Result<()> {
    let hits = &report.hits;
    let searched = &report.registries_searched;
    if ctx.is_quiet() {
        if crate::commands::tg_i18n::current_lang() == crate::commands::tg_i18n::UiLang::Ru {
            ctx.summary(&format!(
                "Результаты поиска: {} · проверено реестров: {}",
                hits.len(),
                searched.len()
            ));
            return Ok(());
        }
        ctx.summary(&format!(
            "vibe search: {} hit{} across {} registr{}",
            hits.len(),
            if hits.len() == 1 { "" } else { "s" },
            searched.len(),
            if searched.len() == 1 { "y" } else { "ies" },
        ));
        return Ok(());
    }

    human::render(ctx, report)
}
