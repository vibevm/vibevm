//! Local-only data for the Telegram workspace screen.

use anyhow::Result;
use vibe_core::{GlobalRegistryConfig, manifest::RegistryType};
#[path = "data/cache.rs"]
mod cache;
#[path = "data/local.rs"]
mod local;
#[cfg(test)]
#[path = "data/tests.rs"]
mod passive_tests;

#[derive(Clone, Debug, Default)]
pub(super) struct Snapshot {
    pub accounts: Vec<Account>,
    pub unbound: Vec<Repo>,
    pub cache_bytes: u64,
    pub daemon: Daemon,
    pub torrent: super::torrent_data::TorrentSnapshot,
}

/// Aliases and IDs are routing values, not display strings. Render with `label`.
#[derive(Clone, Debug, Default)]
pub(super) struct Account {
    pub alias: String,
    pub display_name: String,
    pub id: String,
    /// Immutable local routing identity, never a display label.
    pub account_id: String,
    pub write_pin_enabled: bool,
    pub is_default: bool,
    pub storage: String,
    pub cache_bytes: u64,
    pub session_present: bool,
    pub repos: Vec<Repo>,
}

/// `name` and `account_alias` are routing values, not display strings.
#[derive(Clone, Debug, Default)]
pub(super) struct Repo {
    pub name: String,
    pub mode: String,
    pub enabled: bool,
    pub channel_label: String,
    /// Allowlisted public URL, never a display label or an invite.
    pub public_source: Option<String>,
    pub depth: u32,
    pub account_alias: Option<String>,
    pub via_default: bool,
    pub cached_package_count: Option<usize>,
    pub cached_generation: Option<u64>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Daemon {
    pub running: bool,
    pub pid: Option<u32>,
    pub mode: Option<String>,
    /// A descriptor does not report session counts; only an explicit check can.
    pub active_sessions: Option<usize>,
}

/// Sanitize every user-controlled name at the rendering boundary.
pub(super) fn label(value: &str) -> String {
    let digits = value.chars().filter(|c| c.is_numeric()).count();
    let lower = value.to_ascii_lowercase();
    let numeric = digits > 0 && value.chars().all(|c| c.is_numeric() || "+- ()".contains(c));
    let suspicious = numeric
        || digits >= 7
        || value.len() > 32
        || lower.contains("token")
        || lower.contains("secret")
        || lower.contains("key")
        || lower.contains("invite")
        || value.chars().any(|c| c.is_control());
    if suspicious {
        return "…".into();
    }
    vibe_registry::spot::progress::safe_label(value)
}

pub(super) fn load() -> Result<Snapshot> {
    load_snapshot(true)
}

/// Search warm-up reads only local metadata; it never creates a transport.
pub(super) fn load_for_search() -> Result<Snapshot> {
    load_snapshot(false)
}

fn load_snapshot(probe_daemon: bool) -> Result<Snapshot> {
    let settings = crate::commands::secrets::admitted_settings()?;
    load_at(&settings, probe_daemon)
}

fn load_at(settings: &std::path::Path, probe_daemon: bool) -> Result<Snapshot> {
    let layout = vibe_registry::spot::accounts::SpotStorageLayout::from_settings_dir(settings);
    let (accounts, cache_bytes) = local::accounts(&layout)?;
    let mut snapshot = Snapshot {
        accounts,
        cache_bytes,
        torrent: super::torrent_data::load(settings)?,
        ..Snapshot::default()
    };
    if let Some(bytes) = local::read_bounded(&settings.join("registry.toml"), local::MAX_CONFIG)? {
        let config: GlobalRegistryConfig = toml::from_str(std::str::from_utf8(&bytes)?)
            .map_err(|_| anyhow::anyhow!("invalid local registry metadata"))?;
        let mut budget = cache::Budget::default();
        for registry in config.registries {
            if registry.effective_type() != RegistryType::Spot {
                continue;
            }
            let Some(spot) = registry.spot.as_ref() else {
                continue;
            };
            let mode = if spot.carrier.is_some() {
                "raw"
            } else if spot.key_ref.is_some() {
                "encrypted"
            } else {
                "plain"
            };
            let cached = cache::repo(&layout, &snapshot, spot, mode, &mut budget);
            let repo = Repo {
                name: registry.name,
                mode: mode.into(),
                enabled: registry.enabled,
                channel_label: cached
                    .as_ref()
                    .map(|c| c.label.clone())
                    .unwrap_or_else(|| "—".into()),
                public_source: share_source(spot.registry.url.as_deref(), spot.key_ref.is_some()),
                depth: spot.effective_depth(),
                account_alias: spot.account.clone(),
                via_default: matches!(spot.account.as_deref(), None | Some("default")),
                cached_package_count: cached.as_ref().map(|c| c.packages),
                cached_generation: cached.as_ref().map(|c| c.generation),
            };
            bind(&mut snapshot, repo);
        }
    }
    if probe_daemon {
        snapshot.daemon = local::daemon(settings);
    }
    Ok(snapshot)
}

fn share_source(url: Option<&str>, encrypted: bool) -> Option<String> {
    if encrypted {
        return None;
    }
    url.filter(|url| url.starts_with("https://t.me/"))
        .and_then(super::super::share_modal::public_source)
}

fn bind(snapshot: &mut Snapshot, mut repo: Repo) {
    repo.via_default = matches!(repo.account_alias.as_deref(), None | Some("default"));
    let target = match repo.account_alias.as_deref() {
        None | Some("default") => snapshot.accounts.iter().position(|a| a.is_default),
        Some(alias) => snapshot
            .accounts
            .iter()
            .position(|a| a.alias == alias || a.id == alias),
    };
    if let Some(index) = target {
        repo.account_alias = Some(snapshot.accounts[index].alias.clone());
        snapshot.accounts[index].repos.push(repo);
    } else {
        snapshot.unbound.push(repo);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_explicit_default_and_missing_bindings() {
        let mut s = Snapshot {
            accounts: vec![
                Account {
                    alias: "first".into(),
                    is_default: true,
                    ..Account::default()
                },
                Account {
                    alias: "second".into(),
                    ..Account::default()
                },
            ],
            ..Snapshot::default()
        };
        for (name, alias) in [
            ("implicit", None),
            ("portable", Some("default")),
            ("explicit", Some("second")),
            ("missing", Some("absent")),
        ] {
            bind(
                &mut s,
                Repo {
                    name: name.into(),
                    account_alias: alias.map(str::to_owned),
                    ..Repo::default()
                },
            );
        }
        assert_eq!(s.accounts[0].repos.len(), 2);
        assert_eq!(s.accounts[1].repos[0].name, "explicit");
        assert_eq!(s.unbound[0].name, "missing");
        s.accounts[0].is_default = false;
        bind(
            &mut s,
            Repo {
                name: "no-default".into(),
                ..Repo::default()
            },
        );
        assert_eq!(s.unbound.len(), 2);
    }

    #[test]
    fn share_sources_are_explicit_public_and_never_encrypted_or_display_labels() {
        assert_eq!(
            share_source(Some("https://t.me/PublicRepo"), false).as_deref(),
            Some("https://t.me/publicrepo")
        );
        for (url, encrypted) in [
            (Some("https://t.me/publicrepo"), true),
            (Some("https://t.me/+INVITE_SENTINEL"), false),
            (Some("https://t.me/c/123"), false),
            (Some("https://t.me/publicrepo?token=SECRET"), false),
            (Some("Channel title"), false),
            (Some("https://github.com/org/repo"), false),
            (None, false),
        ] {
            assert!(share_source(url, encrypted).is_none());
        }
    }

    #[test]
    fn labels_hide_sensitive_values() {
        for input in [
            "+12025550123",
            "12025550123",
            "123",
            "１２３４５６７８９",
            "https://t.me/+secret",
            "token-abc",
            "abcdefghijklmnopqrstuvwxyz1234567890",
            "bad\u{1b}name",
        ] {
            assert_eq!(label(input), "…");
        }
        assert_eq!(label("work"), "work");
    }
}
