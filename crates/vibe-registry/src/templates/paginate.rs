specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-075#TEMPLATE-DOMAIN-SEAM");
use super::*;
use std::collections::BTreeSet;
use vibe_core::manifest::PaginationMode;

const MAX_PAGES: usize = 50;

/// Controls the amount of version discovery and whether it may contact upstream.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DomainQuery {
    /// Stop after a page supplies this many distinct usable versions in total.
    pub limit: Option<usize>,
    /// Never contact upstream, independent of the layer posture.
    pub force_cache_only: bool,
}

impl TemplateLayer {
    pub(super) fn load_pages(
        &self,
        t: &ActiveTemplate,
        q: DomainQuery,
    ) -> Result<(Option<CachedVersionList>, bool), TemplateError> {
        let Some(first) = t.section.resolved_version_list_url() else {
            return Ok((None, false));
        };
        let cache = self.cache(&t.group, &t.name);
        let cached = cache.read_version_list()?;
        if q.force_cache_only
            || self.posture.is_offline()
            || cached.as_ref().is_some_and(|c| c.frozen_snapshot)
        {
            return cached.map(|c| (Some(c), true)).ok_or_else(|| {
                cache.missing(Document::VersionList.label(), cache.version_list_path())
            });
        }
        let enough = match &cached {
            Some(c) if c.complete => true,
            Some(c) if q.limit.is_some() => {
                let mut versions = BTreeSet::new();
                for doc in c.page_documents() {
                    versions.extend(self.page_versions(t, doc)?);
                }
                q.limit.is_some_and(|n| versions.len() >= n)
            }
            _ => false,
        };
        let ttl = t
            .section
            .version_list_ttl
            .map_or(self.ttl, |v| v.as_duration());
        if self.posture == Posture::Cached
            && enough
            && cached.as_ref().is_some_and(|c| !c.is_stale(ttl, self.now))
        {
            return Ok((cached, true));
        }
        let caps = t.section.versions.capabilities();
        let paginated = caps.pagination == PaginationMode::LinkHeader;
        let chosen = choose_url(Document::VersionList, &t.coordinate(), &first)?;
        let validator = cached
            .as_ref()
            .filter(|c| self.posture == Posture::Online && enough && c.source_url == chosen);
        let mut url = first;
        let mut seen = BTreeSet::new();
        let mut valid = BTreeSet::new();
        let mut out: Option<CachedVersionList> = None;
        loop {
            let first_page = out.is_none();
            let validators = validator.filter(|_| first_page);
            seen.insert(url.clone());
            let request = ConditionalRequest {
                document: Document::VersionList,
                package: &t.coordinate(),
                url: &url,
                accept: caps.accept_header,
                if_none_match: validators.and_then(|c| c.etag.as_deref()),
                if_modified_since: validators.and_then(|c| c.last_modified.as_deref()),
            };
            let page = match self.transport.read_conditional(&request) {
                Err(error) => {
                    if let Some(c) = out.as_mut() {
                        c.partial_reason = Some(error.to_string());
                        break;
                    }
                    if cached.is_some() {
                        tracing::warn!(
                            "{}: version refresh failed ({error}); using cache",
                            t.coordinate()
                        );
                        return Ok((cached, true));
                    }
                    return Err(error);
                }
                Ok(ConditionalOutcome::NotModified {
                    chosen_url,
                    etag,
                    last_modified,
                }) => {
                    if let Some(mut c) = validators
                        .filter(|c| {
                            c.source_url == chosen_url
                                && (c.etag.is_some() || c.last_modified.is_some())
                        })
                        .cloned()
                    {
                        c.fetched_at = vibe_core::timestamp::format_unix_utc(self.now);
                        c.etag = etag.or(c.etag);
                        c.last_modified = last_modified.or(c.last_modified);
                        cache.write_version_list(&c)?;
                        return Ok((Some(c), true));
                    }
                    let reason = "unexpected HTTP 304 without matching cached validator";
                    if let Some(c) = out.as_mut() {
                        c.partial_reason = Some(reason.into());
                        break;
                    }
                    return Err(TemplateError::Fetch {
                        package: t.coordinate(),
                        what: Document::VersionList.label().into(),
                        url,
                        reason: reason.into(),
                    });
                }
                Ok(ConditionalOutcome::Modified(page)) => page,
            };
            if paginated {
                match self.page_versions(t, &page.body) {
                    Ok(v) => valid.extend(v),
                    Err(error) => {
                        if let Some(c) = out.as_mut() {
                            c.partial_reason = Some(error.to_string());
                            break;
                        }
                        return Err(error);
                    }
                }
            }
            let c = out.get_or_insert_with(|| {
                let mut c = CachedVersionList::of(&page.chosen_url, page.body.clone(), self.now);
                c.etag = page.etag;
                c.last_modified = page.last_modified;
                c
            });
            if !paginated {
                break;
            }
            c.pages.push(page.body);
            seen.insert(page.chosen_url);
            c.next_url = page.next_url;
            c.complete = c.next_url.is_none();
            let Some(next) = &c.next_url else {
                break;
            };
            let reason = if seen.contains(next) {
                Some("pagination cursor repeated")
            } else if c.pages.len() >= MAX_PAGES {
                Some("reached maximum page limit (50)")
            } else if q.limit.is_some_and(|n| valid.len() >= n) {
                Some("requested version limit reached")
            } else {
                None
            };
            if let Some(reason) = reason {
                c.partial_reason = Some(reason.into());
                break;
            }
            url = next.clone();
        }
        if let Some(c) = &out {
            cache.write_version_list(c)?;
        }
        Ok((out, false))
    }
    fn page_versions(
        &self,
        t: &ActiveTemplate,
        body: &str,
    ) -> Result<BTreeSet<semver::Version>, TemplateError> {
        vibe_template::parse_version_page(&t.section, Some(body))
            .map(|(rows, _)| rows.into_iter().map(|r| r.version).collect())
            .map_err(|e| TemplateError::Declaration {
                package: t.coordinate(),
                reason: e.to_string(),
            })
    }
}
