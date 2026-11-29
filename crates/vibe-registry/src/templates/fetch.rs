//! Fetching a template's two external documents — and nothing else.
//!
//! Every fetch here is an ordinary transfer through the operation's
//! controlled transport and the remap Locator (PROP-075
//! `#TEMPLATE-CACHE`, PROP-066 `#locator`), so a closed network
//! redirects a template's inputs with the rows it already uses and
//! `vibe remap explain` answers for them. The two artifact kinds are
//! [`ArtifactKind::TemplateIndex`] and [`ArtifactKind::TemplateDigest`]
//! (AV-FMT-004) — two vocabulary members, no new routing mechanism and
//! no new config table.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-075#TEMPLATE-CACHE");

use specmark::spec;
use std::time::Duration;

use vibe_core::remap::{Artifact, ArtifactKind};

use super::error::TemplateError;
use crate::http_admission::ManagedHttpClient;

mod local;
pub use local::local_file;

/// How long a template-document read waits. The same ten seconds the
/// index client gives a file read: these are small documents on a
/// release host, and a template that cannot answer in ten seconds is a
/// template a user should hear about rather than wait for.
const FETCH_TIMEOUT: Duration = Duration::from_secs(10);

/// Which of the two documents is being read — the word every refusal and
/// every cache message uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Document {
    /// The version list.
    VersionList,
    /// One version's digest document.
    Digests,
}

impl Document {
    /// The artifact kind this document is fetched as.
    ///
    /// ```
    /// use vibe_core::remap::ArtifactKind;
    /// use vibe_registry::templates::Document;
    ///
    /// assert_eq!(Document::VersionList.kind(), ArtifactKind::TemplateIndex);
    /// assert_eq!(Document::Digests.kind(), ArtifactKind::TemplateDigest);
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-075#TEMPLATE-CACHE")]
    pub fn kind(self) -> ArtifactKind {
        match self {
            Document::VersionList => ArtifactKind::TemplateIndex,
            Document::Digests => ArtifactKind::TemplateDigest,
        }
    }

    /// The noun a message names it by.
    ///
    /// ```
    /// use vibe_registry::templates::Document;
    ///
    /// assert_eq!(Document::VersionList.label(), "version list");
    /// assert_eq!(Document::Digests.label(), "digest document");
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-075#TEMPLATE-CACHE")]
    pub fn label(self) -> &'static str {
        match self {
            Document::VersionList => "version list",
            Document::Digests => "digest document",
        }
    }
}

/// Where a template document is actually read from, and how.
///
/// Implemented once for production ([`HttpTransport`]) and once per test
/// over a local directory, which is what lets every CLI test of the
/// template layer run with no socket at all — the rule the campaign's
/// own constraint states and `tests/` holds.
/// ```
/// use vibe_registry::templates::{Document, Fetched, TemplateError, TemplateTransport};
///
/// /// A transport over one document held in memory — the shape every
/// /// offline test of the template layer uses.
/// struct Served(&'static str, &'static str);
/// impl TemplateTransport for Served {
///     fn read(
///         &self,
///         document: Document,
///         package: &str,
///         url: &str,
///     ) -> Result<Fetched, TemplateError> {
///         if url == self.0 {
///             return Ok(Fetched { chosen_url: url.to_string(), body: self.1.to_string() });
///         }
///         Err(TemplateError::Fetch {
///             package: package.to_string(),
///             what: document.label().to_string(),
///             url: url.to_string(),
///             reason: "no such document".to_string(),
///         })
///     }
/// }
///
/// let transport: &dyn TemplateTransport = &Served("https://e.invalid/i.json", "[]");
/// let fetched = transport.read(Document::VersionList, "org.e/tool", "https://e.invalid/i.json")?;
/// assert_eq!(fetched.body, "[]");
/// let refusal = transport
///     .read(Document::Digests, "org.e/tool", "https://e.invalid/other")
///     .unwrap_err();
/// assert_eq!(refusal.code(), "template_fetch_failed");
/// # Ok::<(), vibe_registry::templates::TemplateError>(())
/// ```
pub trait TemplateTransport {
    /// Read one document. `url` is the **declared** URL; the
    /// implementation passes it through the Locator itself, because the
    /// chosen URL is what the cache envelope and the lock record must
    /// carry.
    fn read(&self, document: Document, package: &str, url: &str) -> Result<Fetched, TemplateError>;
    /// Read one page, optionally revalidating an existing representation.
    fn read_conditional(
        &self,
        req: &ConditionalRequest<'_>,
    ) -> Result<ConditionalOutcome, TemplateError> {
        let f = self.read(req.document, req.package, req.url)?;
        Ok(ConditionalOutcome::Modified(FetchedPage {
            chosen_url: f.chosen_url,
            body: f.body,
            etag: None,
            last_modified: None,
            next_url: None,
        }))
    }
}

/// One fetched document and the URL it actually came from.
///
/// ```
/// use vibe_registry::templates::Fetched;
///
/// let fetched = Fetched {
///     chosen_url: "https://mirror.corp/index.json".to_string(),
///     body: "[]".to_string(),
/// };
/// assert_eq!(fetched.body, "[]");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
    /// The URL after remap — what the envelope records and the lock
    /// record's `source_url` / `digest_url` carry.
    pub chosen_url: String,
    /// The document's bytes as text.
    pub body: String,
}

/// The production transport: the operation's controlled HTTP client,
/// with the declared URL passed through the active Locator first.
#[derive(Debug, Default, Clone)]
pub struct HttpTransport;

/// Inputs for one HTTP request; validators refer to the first cached page.
pub struct ConditionalRequest<'a> {
    /// Artifact being read.
    pub document: Document,
    /// Package coordinate for admission and diagnostics.
    pub package: &'a str,
    /// Requested URL before remap.
    pub url: &'a str,
    /// Requested representation.
    pub accept: Option<&'a str>,
    /// Previously observed entity tag.
    pub if_none_match: Option<&'a str>,
    /// Previously observed modification date.
    pub if_modified_since: Option<&'a str>,
}
/// Result of reading or revalidating a page.
#[derive(Debug)]
pub enum ConditionalOutcome {
    /// New representation, including pagination metadata.
    Modified(FetchedPage),
    /// Cached bytes remain current.
    NotModified {
        /// Effective URL.
        chosen_url: String,
        /// Updated entity tag, when supplied.
        etag: Option<String>,
        /// Updated modification date, when supplied.
        last_modified: Option<String>,
    },
}
/// Response body and metadata of one fetched page.
#[derive(Debug)]
pub struct FetchedPage {
    /// Effective URL after remap.
    pub chosen_url: String,
    /// Verbatim response text.
    pub body: String,
    /// Response entity tag.
    pub etag: Option<String>,
    /// Response modification date.
    pub last_modified: Option<String>,
    /// Next page, resolved against the responding endpoint.
    pub next_url: Option<String>,
}
/// Extract the target of a next relation, leaving relative references relative.
/// ```
/// use vibe_registry::templates::parse_link_next;
/// assert_eq!(parse_link_next("<?page=2>; rel=\"next\"" ).as_deref(),Some("?page=2"));
/// ```
pub fn parse_link_next(header: &str) -> Option<String> {
    let mut rest = header;
    while let Some(link) = rest.trim_start().strip_prefix('<') {
        let (target, tail) = link.split_once('>')?;
        let mut quoted = false;
        let mut escaped = false;
        let comma = tail.char_indices().find_map(|(i, c)| {
            if escaped {
                escaped = false;
            } else if quoted && c == '\\' {
                escaped = true;
            } else if c == '"' {
                quoted = !quoted;
            } else if !quoted && c == ',' {
                return Some(i);
            }
            None
        });
        let params = &tail[..comma.unwrap_or(tail.len())];
        rest = comma.map_or("", |i| &tail[i + 1..]);
        if params
            .split(';')
            .filter_map(|p| p.trim().split_once('='))
            .any(|(k, v)| {
                k.eq_ignore_ascii_case("rel")
                    && v.trim()
                        .trim_matches('"')
                        .split_ascii_whitespace()
                        .any(|rel| rel.eq_ignore_ascii_case("next"))
            })
        {
            return Some(target.into());
        }
    }
    None
}
impl TemplateTransport for HttpTransport {
    fn read(&self, document: Document, package: &str, url: &str) -> Result<Fetched, TemplateError> {
        match self.read_conditional(&ConditionalRequest {
            document,
            package,
            url,
            accept: None,
            if_none_match: None,
            if_modified_since: None,
        })? {
            ConditionalOutcome::Modified(p) => Ok(Fetched {
                chosen_url: p.chosen_url,
                body: p.body,
            }),
            ConditionalOutcome::NotModified { chosen_url, .. } => Err(TemplateError::Fetch {
                package: package.into(),
                what: document.label().into(),
                url: chosen_url,
                reason: "unexpected HTTP 304".into(),
            }),
        }
    }
    fn read_conditional(
        &self,
        req: &ConditionalRequest<'_>,
    ) -> Result<ConditionalOutcome, TemplateError> {
        let (document, package, url) = (req.document, req.package, req.url);
        let chosen = choose_url(document, package, url)?;
        let failure = |reason: String| TemplateError::Fetch {
            package: package.to_string(),
            what: document.label().to_string(),
            url: chosen.clone(),
            reason,
        };
        // A `[[remap]]` row of a closed network puts these documents on
        // this filesystem (PROP-066 `#locator`), and a mirror snapshot is
        // exactly that: read them off disk rather than hand a `file://`
        // or a bare path to an HTTP client, which cannot take one. The
        // declaration itself stays the credential-free HTTPS URL
        // `#TEMPLATE-DIGEST-SOURCE` requires — a remap changes where the
        // bytes are found, never what the package declared.
        if let Some(path) = local_file(&chosen, url) {
            let body = local::read(&path).map_err(failure)?;
            return Ok(ConditionalOutcome::Modified(FetchedPage {
                chosen_url: chosen,
                body,
                etag: None,
                last_modified: None,
                next_url: None,
            }));
        }
        let client =
            ManagedHttpClient::legacy(FETCH_TIMEOUT).map_err(|error| TemplateError::Fetch {
                package: package.to_string(),
                what: document.label().to_string(),
                url: chosen.clone(),
                reason: error.to_string(),
            })?;
        let mut request = client.get(&chosen).header("User-Agent", "vibevm");
        for (name, value) in [
            ("Accept", req.accept),
            ("If-None-Match", req.if_none_match),
            ("If-Modified-Since", req.if_modified_since),
        ] {
            if let Some(v) = value {
                request = request.header(name, v);
            }
        }

        let response = crate::http_admission::get(&client, request, &chosen, None)
            .map_err(|error| failure(error.to_string()))?;
        let header = |k: &str| {
            response
                .headers()
                .get(k)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned)
        };
        let etag = header("etag");
        let last_modified = header("last-modified");
        let code = response.status().as_u16();
        if code == 304 {
            return Ok(ConditionalOutcome::NotModified {
                chosen_url: chosen,
                etag,
                last_modified,
            });
        }
        if code == 429 || (code == 403 && header("x-ratelimit-remaining").as_deref() == Some("0")) {
            return Err(failure(format!("HTTP {code} rate limited")));
        }
        if !response.status().is_success() {
            return Err(failure(format!("HTTP {code}")));
        }
        let next_url = response
            .headers()
            .get_all("link")
            .iter()
            .filter_map(|v| v.to_str().ok())
            .find_map(parse_link_next)
            .map(|link| {
                let url = response
                    .url()
                    .join(&link)
                    .map_err(|e| failure(e.to_string()))?;
                if !matches!(url.scheme(), "https" | "http")
                    || !url.username().is_empty()
                    || url.password().is_some()
                {
                    return Err(failure("invalid pagination URL".into()));
                }
                Ok(url.to_string())
            })
            .transpose()?;
        let body = response.text().map_err(|e| failure(e.to_string()))?;
        Ok(ConditionalOutcome::Modified(FetchedPage {
            chosen_url: chosen,
            body,
            etag,
            last_modified,
            next_url,
        }))
    }
}

/// The declared URL after the Locator has had its say. A refusal is
/// `remap_denied`, never a silent fall-through to the origin: a closed
/// network that denies a host means it.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-075#TEMPLATE-CACHE")]
pub fn choose_url(document: Document, package: &str, url: &str) -> Result<String, TemplateError> {
    let locator = vibe_core::remap::active();
    if locator.is_empty() {
        return Ok(url.to_string());
    }
    let artifact = Artifact::new(document.kind())
        .with_url(url)
        .with_package(package);
    locator
        .choose_url(&artifact)
        .map_err(|refusal| TemplateError::RemapDenied {
            package: package.to_string(),
            what: document.label().to_string(),
            url: url.to_string(),
            reason: refusal.to_string(),
        })
}
