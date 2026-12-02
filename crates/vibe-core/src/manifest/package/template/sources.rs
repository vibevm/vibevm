specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-075#TEMPLATE-SOURCE-KINDS");
use super::{TemplateSection, VersionSource};

/// How discovery obtains a complete version list.
#[specmark::spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-075#TEMPLATE-DISCOVERY")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaginationMode {
    /// Records are embedded in the manifest.
    None,
    /// One response contains all records.
    SingleDocument,
    /// Follow the next page advertised by the HTTP Link header.
    LinkHeader,
}

/// Request properties shared by fetchers and mirrors.
///
/// ```
/// use vibe_core::manifest::{PaginationMode, TemplateSection};
/// let section: TemplateSection = toml::from_str("[versions]\nkind='npm'\npackage='typescript'")?;
/// assert_eq!(section.versions.capabilities().pagination, PaginationMode::SingleDocument);
/// assert_eq!(section.resolved_version_list_url().as_deref(), Some("https://registry.npmjs.org/typescript"));
/// # Ok::<(), toml::de::Error>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceCapabilities {
    /// How many upstream documents are needed.
    pub pagination: PaginationMode,
    /// Requested response representation.
    pub accept_header: Option<&'static str>,
    /// Whether a cached response can be revalidated.
    pub conditional_refresh: bool,
}

impl VersionSource {
    /// Whether a parsed version passes the inclusive bounds and prerelease policy.
    pub fn admits(&self, version: &semver::Version) -> bool {
        match self {
            Self::List { .. } => true,
            Self::Json {
                min,
                max,
                prerelease,
                ..
            }
            | Self::Npm {
                min,
                max,
                prerelease,
                ..
            }
            | Self::Pypi {
                min,
                max,
                prerelease,
                ..
            }
            | Self::GithubReleases {
                min,
                max,
                prerelease,
                ..
            } => {
                min.as_ref().is_none_or(|m| version >= m)
                    && max.as_ref().is_none_or(|m| version <= m)
                    && (version.pre.is_empty() || prerelease.includes_prerelease())
            }
        }
    }
    /// Describe the request without contacting the upstream.
    pub fn capabilities(&self) -> SourceCapabilities {
        use PaginationMode::*;
        let (pagination, accept_header) = match self {
            Self::List { .. } => (None, Option::None),
            Self::Json { .. } | Self::Npm { .. } => (SingleDocument, Some("application/json")),
            Self::Pypi { .. } => (
                SingleDocument,
                Some("application/vnd.pypi.simple.v1+json, application/json;q=0.9"),
            ),
            Self::GithubReleases { .. } => (LinkHeader, Some("application/vnd.github+json")),
        };
        SourceCapabilities {
            pagination,
            accept_header,
            conditional_refresh: pagination != None,
        }
    }
}

impl TemplateSection {
    /// First document URL, including registry defaults and project normalization.
    pub fn resolved_version_list_url(&self) -> Option<String> {
        match &self.versions {
            VersionSource::Json { url, .. } => Some(url.clone()),
            VersionSource::List { .. } => None,
            VersionSource::Npm {
                package, registry, ..
            } => Some(format!(
                "{}/{}",
                registry
                    .as_deref()
                    .unwrap_or("https://registry.npmjs.org")
                    .trim_end_matches('/'),
                package.replace('/', "%2F")
            )),
            VersionSource::Pypi {
                package, index_url, ..
            } => Some(format!(
                "{}/{}/",
                index_url
                    .as_deref()
                    .unwrap_or("https://pypi.org/simple")
                    .trim_end_matches('/'),
                package
                    .split(['-', '_', '.'])
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("-")
                    .to_ascii_lowercase()
            )),
            VersionSource::GithubReleases {
                repo,
                api_base,
                per_page,
                ..
            } => Some(format!(
                "{}/repos/{repo}/releases?per_page={}",
                api_base
                    .as_deref()
                    .unwrap_or("https://api.github.com")
                    .trim_end_matches('/'),
                per_page.unwrap_or(100)
            )),
        }
    }
}
