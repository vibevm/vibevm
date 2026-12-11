//! Read-only repository inventory for the workspace browser.
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};
use vibe_core::global_registry::GlobalRegistryConfig;
use vibe_core::manifest::{Lockfile, Manifest, RegistrySection, RegistryType};
use vibe_registry::spot::catalog::SpotCatalogClient;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RepoKind {
    SpotRaw,
    SpotPlain,
    SpotEncrypted,
    Git,
    Local,
    Embedded,
    Provider,
}
impl RepoKind {
    pub(super) fn badge(&self) -> &'static str {
        match self {
            Self::SpotRaw => "spot:raw",
            Self::SpotPlain => "spot:plain",
            Self::SpotEncrypted => "spot:enc",
            Self::Provider => "provider",
            Self::Git => "git",
            Self::Local => "local",
            Self::Embedded => "embedded",
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct RepoEntry {
    pub name: String,
    pub kind: RepoKind,
    pub enabled: bool,
    pub channel_or_source: String,
    pub account: Option<String>,
    pub account_id: Option<String>,
    pub depth: Option<u32>,
    pub repo_id: Option<String>,
    pub peer_id: Option<String>,
    pub source_scope: String,
    pub(super) registry: Option<RegistrySection>,
    pub(super) root: PathBuf,
}

#[derive(Debug, Clone)]
pub(super) struct PackageRow {
    pub group: String,
    pub name: String,
    pub version: String,
    pub kind: String,
    pub description: String,
    pub content_sha256: Option<String>,
    pub post_msg_id: Option<i64>,
    pub repo: String,
}

// Treat arbitrary metadata as untrusted: do not render URLs, control sequences,
// credential assignments, or long opaque strings even when embedded in prose.
pub(in crate::commands::workspace_tui) fn safe_text(text: &str) -> String {
    text.split_whitespace()
        .map(|word| {
            let lower = word.to_ascii_lowercase();
            if word.chars().any(char::is_control)
                || lower.contains("://")
                || lower.contains("t.me/")
                || lower.contains("telegram.me/")
                || lower.contains("joinchat")
                || lower.contains("token")
                || lower.contains("secret")
                || lower.contains("password")
                || lower.contains("key=")
                || word.len() > 80
            {
                "[redacted]"
            } else {
                word
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn from_registry(reg: RegistrySection, scope: &str, root: &Path) -> RepoEntry {
    let spot = reg.spot.as_ref();
    let kind = match reg.effective_type() {
        RegistryType::Spot if spot.is_some_and(|s| s.carrier.is_some()) => RepoKind::SpotRaw,
        RegistryType::Spot if spot.is_some_and(|s| s.key_ref.is_some()) => RepoKind::SpotEncrypted,
        RegistryType::Spot => RepoKind::SpotPlain,
        RegistryType::Provider => RepoKind::Provider,
        RegistryType::Localdir => RepoKind::Local,
        _ => RepoKind::Git,
    };
    let cached_peer = spot
        .and_then(|_| vibe_core::settings::settings_dir())
        .and_then(|settings| crate::commands::tg_spot::info::cached_peer(&settings, &reg).ok());
    let label = match kind {
        RepoKind::SpotRaw | RepoKind::SpotPlain | RepoKind::SpotEncrypted => cached_peer
            .as_ref()
            .and_then(|(label, _)| label.as_deref())
            .map(safe_text)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Spot channel".into()),
        RepoKind::Provider => reg
            .provider
            .as_ref()
            .map(|p| safe_text(&format!("{} ({})", p.provider_id, p.namespace_group)))
            .unwrap_or_default(),
        RepoKind::Local => safe_leaf(&reg.url),
        _ => safe_host(&reg.url),
    };
    RepoEntry {
        name: safe_text(&reg.name),
        kind,
        enabled: reg.enabled,
        channel_or_source: match reg.provided_by.as_deref() {
            Some(owner) => format!("{label} · provided by {}", safe_text(owner)),
            None => label,
        },
        account: spot.and_then(|s| s.account.as_deref()).map(safe_text),
        account_id: spot.and_then(|s| {
            let settings = vibe_core::settings::settings_dir()?;
            let accounts =
                vibe_registry::spot::accounts::AccountManager::from_settings_dir(settings)
                    .list_accounts()
                    .ok()?;
            accounts
                .into_iter()
                .find(|a| match s.account.as_deref() {
                    None | Some("default") => a.is_default,
                    Some(alias) => a.alias == alias || a.account_id == alias,
                })
                .map(|a| a.account_id)
        }),
        depth: spot.and_then(|s| s.depth),
        peer_id: cached_peer.map(|(_, id)| id),
        repo_id: spot.and_then(|s| s.repo_id.as_deref()).map(safe_text),
        source_scope: scope.into(),
        registry: Some(reg),
        root: root.to_path_buf(),
    }
}

pub(super) fn load_repos(root: &Path, global_selection: Option<&str>) -> Result<Vec<RepoEntry>> {
    inventory(root, global_selection, false)
}

/// The search index includes shadowed declarations, identified by scope.
pub(super) fn all_repos(root: &Path) -> Result<Vec<RepoEntry>> {
    inventory(root, None, true)
}

fn inventory(root: &Path, global_selection: Option<&str>, all: bool) -> Result<Vec<RepoEntry>> {
    let mut entries = Vec::new();
    let mut names = HashSet::new();
    let manifest = root.join("vibe.toml");
    if manifest.is_file() {
        let project = Manifest::parse_str(&std::fs::read_to_string(manifest)?)?;
        for reg in project.registries {
            // An explicit Telegram-screen jump selects the global Spot declaration,
            // not a same-named project registry or its cached package rows.
            if global_selection == Some(reg.name.as_str()) {
                continue;
            }
            names.insert(reg.name.clone());
            entries.push(from_registry(reg, "project", root));
        }
    }
    for reg in GlobalRegistryConfig::load()?.registries {
        if all || names.insert(reg.name.clone()) {
            entries.push(from_registry(reg, "global", root));
        }
    }
    let embedded = root.join("vibevm/vibepacks");
    if embedded.is_dir() {
        entries.push(RepoEntry {
            name: "embedded".into(),
            kind: RepoKind::Embedded,
            enabled: true,
            channel_or_source: "Embedded packages".into(),
            account: None,
            account_id: None,
            depth: None,
            repo_id: None,
            peer_id: None,
            source_scope: "project".into(),
            registry: None,
            root: embedded,
        });
    }
    Ok(entries)
}

// Only version_dirs is evidence for a package's local location. Registry names alone
// are not identities: global and project registries can shadow one another.
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub(super) struct LocalRepoId(String, String, PathBuf, Option<String>);
impl LocalRepoId {
    fn of(r: &RepoEntry) -> Self {
        Self(
            r.source_scope.clone(),
            r.name.clone(),
            r.root.clone(),
            r.registry.as_ref().map(|reg| reg.url.clone()),
        )
    }
}
#[derive(Default)]
pub(super) struct LocalPathIndex(
    std::collections::HashMap<(LocalRepoId, String, String, String), PathBuf>,
);
impl LocalPathIndex {
    pub fn path(&self, repo: &RepoEntry, row: &PackageRow) -> Option<&Path> {
        if !matches!(repo.kind, RepoKind::Local | RepoKind::Embedded) {
            return None;
        }
        self.0
            .get(&(
                LocalRepoId::of(repo),
                row.group.clone(),
                row.name.clone(),
                row.version.clone(),
            ))
            .map(PathBuf::as_path)
    }
}
pub(super) type IndexedPackages = (Vec<PackageRow>, LocalPathIndex);
pub(super) fn load_packages(
    repo: &RepoEntry,
    offline: bool,
    refresh: bool,
) -> Result<Vec<PackageRow>> {
    Ok(load_indexed(repo, offline, refresh)?.0)
}
pub(super) fn load_indexed(
    repo: &RepoEntry,
    offline: bool,
    refresh: bool,
) -> Result<IndexedPackages> {
    let mut paths = LocalPathIndex::default();
    let rows = load_rows(repo, offline, refresh, &mut paths)?;
    Ok((rows, paths))
}
fn load_rows(
    repo: &RepoEntry,
    offline: bool,
    refresh: bool,
    paths: &mut LocalPathIndex,
) -> Result<Vec<PackageRow>> {
    match repo.kind {
        RepoKind::SpotRaw | RepoKind::SpotPlain | RepoKind::SpotEncrypted => {
            let reg = repo
                .registry
                .as_ref()
                .ok_or_else(|| anyhow!("Missing registry configuration"))?;
            let settings = vibe_core::settings::settings_dir()
                .ok_or_else(|| anyhow!("Settings directory unavailable"))?;
            let cached = || {
                crate::commands::tg_spot::info::cached_catalog(&settings, reg).map(|(_, rows)| rows)
            };
            let can_live = !offline && repo.enabled && contact_allowed(repo, reg)?;
            let entries = if !can_live || !refresh {
                match cached() {
                    Ok(rows) if rows.is_empty() && can_live => live_catalog(&settings, reg)?,
                    Ok(rows) => rows,
                    Err(_) if can_live => live_catalog(&settings, reg)?,
                    Err(_) => return Err(anyhow!("Verified offline index unavailable")),
                }
            } else {
                live_catalog(&settings, reg)?
            };
            Ok(entries
                .into_iter()
                .map(|entry| PackageRow {
                    group: safe_text(&entry.group),
                    name: safe_text(&entry.name),
                    version: safe_text(&entry.version),
                    kind: format!("{:?}", entry.kind).to_lowercase(),
                    description: entry
                        .description
                        .as_deref()
                        .unwrap_or("")
                        .lines()
                        .map(safe_text)
                        .collect::<Vec<_>>()
                        .join("\n"),
                    post_msg_id: entry
                        .part_locators
                        .first()
                        .and_then(|s| s.strip_prefix("msg:"))
                        .and_then(|s| s.parse::<i64>().ok())
                        .filter(|id| *id > 0),
                    content_sha256: Some(entry.content_sha256),
                    repo: repo.name.clone(),
                })
                .collect())
        }
        RepoKind::Local | RepoKind::Embedded => {
            let path = if let Some(reg) = &repo.registry {
                let raw = reg.url.strip_prefix("file://").unwrap_or(&reg.url);
                let path = PathBuf::from(raw);
                if path.is_absolute() {
                    path
                } else {
                    repo.root.join(path)
                }
            } else {
                repo.root.clone()
            };
            local_inventory(&path, repo, paths)
        }
        RepoKind::Provider => Ok(Vec::new()),
        RepoKind::Git => locked_inventory(repo), // No remote or Git process.
    }
}

pub(super) fn contact_allowed(repo: &RepoEntry, reg: &RegistrySection) -> Result<bool> {
    let project = read_project(&repo.root)?;
    let policy = crate::commands::registry::effective_source_policy(project.as_ref())?;
    Ok(!policy.excludes_endpoint(&reg.url)
        && reg.spot.as_ref().is_none_or(|spot| {
            spot.registry
                .url
                .as_deref()
                .is_none_or(|url| !policy.excludes_endpoint(url))
                && spot
                    .data
                    .as_ref()
                    .and_then(|data| data.url.as_deref())
                    .is_none_or(|url| !policy.excludes_endpoint(url))
        }))
}

fn live_catalog(
    settings: &Path,
    reg: &RegistrySection,
) -> Result<Vec<vibe_registry::spot::wire::SpotMetaEntry>> {
    let transport = crate::commands::tg::open_spot_transport(settings, false)
        .map_err(|_| anyhow!("Spot transport unavailable"))?;
    let client = SpotCatalogClient::open(reg, settings, transport, false, None)
        .map_err(|_| anyhow!("Verified Spot index unavailable"))?;
    client
        .search("")
        .map_err(|_| anyhow!("Verified Spot index unavailable"))
}

fn read_project(root: &Path) -> Result<Option<Manifest>> {
    let path = root.join("vibe.toml");
    if !path.is_file() {
        return Ok(None);
    }
    Ok(Some(Manifest::parse_str(&std::fs::read_to_string(path)?)?))
}

fn safe_leaf(raw: &str) -> String {
    let path = raw.strip_prefix("file://").unwrap_or(raw);
    Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .map(safe_text)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Local directory".into())
}

fn safe_host(raw: &str) -> String {
    // Extract only a syntactically valid host. Never display userinfo, path,
    // query or fragment; scp-style Git addresses use the same host-only rule.
    let authority = raw
        .split_once("://")
        .map(|(_, rest)| rest.split('/').next().unwrap_or(""))
        .or_else(|| raw.split_once(':').map(|(host, _)| host))
        .unwrap_or("");
    let host = authority
        .rsplit('@')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("");
    if !host.is_empty()
        && host.len() <= 253
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
    {
        host.to_owned()
    } else {
        "Remote registry".into()
    }
}

fn local_inventory(
    path: &Path,
    repo: &RepoEntry,
    paths: &mut LocalPathIndex,
) -> Result<Vec<PackageRow>> {
    if !path.is_dir() {
        return Ok(Vec::new());
    }
    let registry = crate::registry::application_local_registry(path.to_path_buf())
        .map_err(|_| anyhow!("Local registry unavailable"))?;
    let mut rows = Vec::new();
    for item in vibe_core::layout_registry::version_dirs(registry.root())? {
        let manifest = registry.root().join(item.path()).join("vibe.toml");
        let package = std::fs::read_to_string(manifest)
            .ok()
            .and_then(|s| Manifest::parse_str(&s).ok())
            .and_then(|m| m.package);
        paths.0.insert(
            (
                LocalRepoId::of(repo),
                item.group.to_string(),
                safe_text(&item.name),
                item.version.to_string(),
            ),
            registry.root().join(item.path()),
        );
        rows.push(PackageRow {
            group: item.group.to_string(),
            name: safe_text(&item.name),
            version: item.version.to_string(),
            kind: package
                .as_ref()
                .map(|p| p.kind.to_string())
                .unwrap_or_default(),
            description: package
                .as_ref()
                .and_then(|p| p.description.as_deref())
                .map(safe_text)
                .unwrap_or_default(),
            post_msg_id: None,
            content_sha256: vibe_registry::spot::wire::canonical_package_content_sha256(
                &registry.root().join(item.path()),
            )
            .ok(),
            repo: repo.name.clone(),
        });
    }
    Ok(rows)
}

fn locked_inventory(repo: &RepoEntry) -> Result<Vec<PackageRow>> {
    let path = repo.root.join(Lockfile::FILENAME);
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let lock = Lockfile::read(path).map_err(|_| anyhow!("Project lockfile unavailable"))?;
    let original_name = repo
        .registry
        .as_ref()
        .map(|r| r.name.as_str())
        .unwrap_or(&repo.name);
    Ok(lock
        .packages
        .into_iter()
        .filter(|p| p.registry.as_deref() == Some(original_name))
        .map(|p| PackageRow {
            group: p.group.to_string(),
            name: safe_text(p.name.as_ref()),
            version: p.version.to_string(),
            kind: p.kind.to_string(),
            description: String::new(),
            post_msg_id: None,
            content_sha256: None,
            repo: repo.name.clone(),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn provider_card_and_refresh_are_declaration_only() {
        let root = tempfile::tempdir().unwrap();
        let row:RegistrySection = toml::from_str("name=\"arcade\"\ntype=\"provider\"\nprovider_id=\"arcade\"\nnamespace_group=\"org.arcade\"\nprovider_package=\"org.demo/store@1.2.3\"\nprovided_by=\"org.demo/store@1.2.3\"").unwrap();
        let entry = from_registry(row, "user", root.path());
        assert_eq!(entry.kind.badge(), "provider");
        assert!(entry.channel_or_source.contains("org.demo/store@1.2.3"));
        assert!(load_packages(&entry, false, true).unwrap().is_empty());
    }
    #[test]
    fn sensitive_metadata_is_redacted() {
        let value = safe_text("hello https://t.me/+private token=abc secret=abc");
        assert!(!value.contains("private"));
        assert!(!value.contains("abc"));
    }
    #[test]
    fn git_offline_never_needs_network() {
        let repo = RepoEntry {
            name: "remote".into(),
            kind: RepoKind::Git,
            enabled: true,
            channel_or_source: "Remote registry".into(),
            account: None,
            account_id: None,
            depth: None,
            repo_id: None,
            peer_id: None,
            source_scope: "global".into(),
            registry: None,
            root: PathBuf::new(),
        };
        assert!(load_packages(&repo, true, true).unwrap().is_empty());
    }
}
