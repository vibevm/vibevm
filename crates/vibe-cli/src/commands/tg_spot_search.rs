//! Metadata-only search across enrolled Spot registries. A failed account does not hide other hits.
use super::*;
use crate::output::language::Table;
use vibe_registry::spot::wire::SpotMetaEntry;

#[derive(Serialize)]
pub(crate) struct Hit {
    pub repo: String,
    pub channel: Option<String>,
    pub group: String,
    pub name: String,
    pub version: semver::Version,
    pub description: Option<String>,
    pub content_sha256: String,
}

pub(crate) fn hits(
    settings: &Path,
    reg: &RegistrySection,
    query: &str,
    offline: bool,
) -> Result<Vec<Hit>> {
    let (channel, entries) = if offline {
        let (channel, entries) = super::info::cached_catalog(settings, reg)?;
        (channel, SpotCatalogClient::search_entries(entries, query))
    } else {
        let t = open_spot_transport(settings, false)?;
        let c = SpotCatalogClient::open(reg, settings, t, false, None)?;
        (c.chat_label(), c.search(query)?)
    };
    entries
        .into_iter()
        .map(|e: SpotMetaEntry| {
            Ok(Hit {
                repo: reg.name.clone(),
                channel: channel.clone(),
                group: e.group,
                name: e.name,
                version: e.version.parse()?,
                description: e.description,
                content_sha256: e.content_sha256,
            })
        })
        .collect()
}
pub(super) fn run(
    ctx: &output::Context,
    settings: &Path,
    path: &Path,
    query: &str,
    repo: Option<&str>,
    offline: bool,
) -> Result<()> {
    let regs = if path.exists() {
        GlobalRegistryConfig::load_from(path)?.registries
    } else {
        vec![]
    };
    let mut found = Vec::new();
    let mut errors = Vec::new();
    let mut named = false;
    let policy = crate::commands::registry::effective_source_policy(None)?;
    for reg in regs
        .iter()
        .filter(|r| r.r#type == Some(RegistryType::Spot) && repo.map_or(r.enabled, |n| n == r.name))
    {
        named = true;
        if policy.excludes_endpoint(&reg.url) {
            errors.push(serde_json::json!({"repo":reg.name,"reason":"excluded by source policy"}));
            continue;
        }
        match hits(settings,reg,query,offline){Ok(rows)=>found.extend(rows),Err(_)=>errors.push(serde_json::json!({"repo":reg.name,"reason":tr("Verified index unavailable; check account, connection or cache","Проверенный индекс недоступен; проверьте аккаунт, соединение или кэш")}))}
    }
    if let Some(name) = repo
        && !named
    {
        bail!(
            "{}: {name}",
            tr("Unknown Spot repository", "Неизвестный репозиторий Spot")
        );
    }
    found.sort_by(|a, b| {
        (&a.group, &a.name, std::cmp::Reverse(&a.version), &a.repo).cmp(&(
            &b.group,
            &b.name,
            std::cmp::Reverse(&b.version),
            &b.repo,
        ))
    });
    found.dedup_by(|a, b| {
        a.group == b.group && a.name == b.name && a.version == b.version && a.repo == b.repo
    });
    if ctx.is_json() {
        return ctx.emit_json(&serde_json::json!({"query":query,"hits":found,"errors":errors}));
    }
    for error in errors {
        if let (Some(repo), Some(reason)) = (error["repo"].as_str(), error["reason"].as_str()) {
            ctx.summary(&format!("{repo}: {reason}"));
        }
    }
    if found.is_empty() {
        ctx.summary(tr("No matching packages", "Подходящих пакетов нет"));
        return Ok(());
    }
    let mut table = Table::new(
        [
            tr("Package", "Пакет"),
            tr("Version", "Версия"),
            tr("Repository", "Репозиторий"),
            tr("Description", "Описание"),
        ]
        .map(String::from)
        .into(),
    );
    for h in found {
        table = table.row(vec![
            format!("{}/{}", h.group, h.name),
            h.version.to_string(),
            h.repo,
            h.description.unwrap_or_default(),
        ]);
    }
    ctx.block(&table.render());
    Ok(())
}
