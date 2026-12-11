//! Inspect published identity before acquiring a write-once store entry.
use super::*;
use vibe_app::{Index, Installation, LatestVersion};
use vibe_package_source::InstallResolver;
use vibe_registry::MultiRegistryResolver;

pub(crate) enum Drift {
    None,
    Warned,
    Replace(Box<ResolvedPackage>),
}
impl Packages {
    pub(crate) fn for_request(
        settings: &SettingsRoot,
        registry: Option<&Path>,
        embedded: Option<&Path>,
        offline: bool,
        operation: &vibe_package_source::SourceOperation,
    ) -> Self {
        Self {
            settings: settings.clone(),
            registry: registry.map(Path::to_owned),
            embedded: embedded.map(Path::to_owned),
            offline,
            operation: operation.clone(),
        }
    }
    fn local_root(&self, spelling: &str) -> Result<Option<&Path>> {
        if let Some(root) = self.registry.as_deref() {
            return Ok(Some(root));
        }
        if let Some(root) = self.embedded.as_deref()
            && vibe_app::local_registry_carries(&sources::open_local(root)?, spelling)?
        {
            return Ok(Some(root));
        }
        Ok(None)
    }
    fn global_multi(&self, spelling: &str) -> Result<Box<MultiRegistryResolver>> {
        let resolver = vibe_app::global_resolver(
            self.settings.path(),
            spelling,
            self.offline,
            &self.operation,
        )?;
        match resolver {
            InstallResolver::Multi(m, _)
            | InstallResolver::LockedLocal { held: m, .. }
            | InstallResolver::Embedded {
                declared: Some(m), ..
            } => Ok(m),
            _ => bail!("no configured registry for {spelling}"),
        }
    }
    pub(crate) fn inspect(&self, spelling: &str, record: &Installation) -> Result<LatestVersion> {
        if let Some(r) =
            crate::commands::provider_packages::for_target(&self.settings, &record.package.key())?
        {
            let client = crate::commands::provider_packages::bound(&self.settings, &r.provider_id)?;
            let v = client
                .versions(&r.external_id, self.offline)?
                .into_iter()
                .max()
                .ok_or_else(|| anyhow::anyhow!("provider has no published versions"))?;
            return Ok(LatestVersion {
                version: v.to_string(),
                content_hash: None,
            });
        }
        let held = spot(record);
        if let Some(link) = record
            .source_evidence
            .as_ref()
            .and_then(|e| e.source_url.as_deref())
            .and_then(vibe_registry::spot::share_link::parse_telegram_message_link)
        {
            bail!("{}", link.no_update_channel(spelling));
        }
        if held.is_none()
            && let Some(root) = self.local_root(spelling)?
        {
            let r = vibe_app::from_local_registry(&sources::open_local(root)?, root, spelling)?;
            return Ok(LatestVersion {
                content_hash: r.effective_content_hash(),
                version: r.package.version,
            });
        }
        let (version, content_hash) = self
            .global_multi(spelling)?
            .inspect_upstream_version_and_hash(&vibe_app::qualified_ref(spelling)?, held)?;
        Ok(LatestVersion {
            version: version.to_string(),
            content_hash,
        })
    }
    pub(crate) fn drift(
        &self,
        ctx: &output::Context,
        spelling: &str,
        refresh: bool,
    ) -> Result<Drift> {
        let reference = vibe_app::qualified_ref(spelling)?;
        let index = Index::load(&self.settings)?;
        let matching: Vec<_> = index
            .installations
            .values()
            .filter(|r| {
                r.package.group == reference.group.as_ref().map_or("", |g| g.as_str())
                    && r.package.name == reference.name.as_str()
                    && semver::Version::parse(&r.package.version)
                        .is_ok_and(|v| reference.version.matches(&v))
            })
            .collect();
        let Some(first) = matching.iter().find(|r| r.content_hash.is_some()) else {
            return Ok(Drift::None);
        };
        if matching
            .iter()
            .any(|r| spot(r).map(|s| s.0) != spot(first).map(|s| s.0))
        {
            bail!("ambiguous installed source for {spelling}");
        }
        if first
            .source_evidence
            .as_ref()
            .and_then(|e| e.source_url.as_deref())
            .and_then(vibe_registry::spot::share_link::parse_telegram_message_link)
            .is_some()
        {
            return Ok(Drift::None);
        }
        let latest = self.inspect(spelling, first)?;
        let Some(record) = matching
            .into_iter()
            .find(|r| r.package.version == latest.version)
        else {
            return Ok(Drift::None);
        };
        let (Some(old), Some(new)) = (&record.content_hash, &latest.content_hash) else {
            return Ok(Drift::None);
        };
        if old == new {
            return Ok(Drift::None);
        }
        let exact = format!(
            "{}/{}@={}",
            record.package.group, record.package.name, record.package.version
        );
        if !refresh {
            let short = |s: &str| {
                format!(
                    "sha256:{}",
                    s.trim_start_matches("sha256:")
                        .chars()
                        .take(12)
                        .collect::<String>()
                )
            };
            let (old, new) = (short(old), short(new));
            let message = crate::commands::tg_i18n::current_lang();
            let text = match message {
                crate::commands::tg_i18n::UiLang::En => format!(
                    "{exact}: installed {old}; upstream now serves {new}. Installation left untouched. Run `vibe install -g {exact} --refresh`."
                ),
                crate::commands::tg_i18n::UiLang::Ru => format!(
                    "{exact}: установлен {old}, в источнике теперь {new}. Установка оставлена без изменений. Выполните `vibe install -g {exact} --refresh`."
                ),
            };
            ctx.diagnostic(&text);
            return Ok(Drift::Warned);
        }
        let pkg = vibe_app::qualified_ref(&exact)?;
        let r = if let Some((locator, alias)) = spot(record) {
            let m = self.global_multi(&exact)?;
            ResolvedPackage::from_cached(
                m.fetch_spot_update_with_refresh(
                    &pkg,
                    locator,
                    alias,
                    &vibe_registry::store::store_root()?,
                    true,
                )?,
                &exact,
            )?
        } else if self.local_root(&exact)?.is_some() {
            resolve_package_newest(
                &self.settings,
                self.registry.as_deref(),
                self.embedded.as_deref(),
                &exact,
                self.offline,
                &self.operation,
            )?
        } else {
            let m = self.global_multi(&exact)?.with_refresh_store(true);
            let selected = m.resolve(&pkg)?;
            ResolvedPackage::from_cached(
                m.fetch(&selected, &vibe_registry::store::store_root()?)?,
                &exact,
            )?
        };
        Ok(Drift::Replace(Box::new(r)))
    }
}
fn spot(r: &Installation) -> Option<(&str, Option<&str>)> {
    let e = r.source_evidence.as_ref()?;
    Some((
        e.source_url
            .as_deref()
            .filter(|s| vibe_registry::spot::is_spot_locator(s))?,
        e.registry.as_deref(),
    ))
}
