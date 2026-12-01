//! Local-only data for the Telegram workspace screen.

use anyhow::Result;
use vibe_core::{GlobalRegistryConfig, manifest::RegistryType};
use vibe_registry::spot::accounts::AccountProtection;

#[derive(Clone, Debug, Default)]
pub(super) struct Snapshot {
    pub accounts: Vec<Account>,
    pub unbound: Vec<Repo>,
    pub cache_bytes: u64,
    pub daemon: Daemon,
}

/// Aliases and IDs are routing values, not display strings. Render with `label`.
#[derive(Clone, Debug, Default)]
pub(super) struct Account {
    pub alias: String,
    pub display_name: String,
    pub id: String,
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
}

#[derive(Clone, Debug, Default)]
pub(super) struct Daemon {
    pub running: bool,
    pub pid: Option<u32>,
    pub mode: Option<String>,
}

/// Sanitize every user-controlled name at the rendering boundary.
pub(super) fn label(value: &str) -> String {
    let digits = value.chars().filter(|c| c.is_ascii_digit()).count();
    let lower = value.to_ascii_lowercase();
    let suspicious = digits >= 7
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
    let manager = crate::commands::tg::account_manager(&settings);
    let accounts = manager
        .list_accounts()?
        .into_iter()
        .map(|account| Account {
            alias: account.alias,
            display_name: account.display_name,
            id: account.account_id,
            is_default: account.is_default,
            storage: match account.protection {
                AccountProtection::OsKeyring => "keyring",
                AccountProtection::FileOnly => "file",
            }
            .into(),
            cache_bytes: account.cache_bytes,
            session_present: account.session_present,
            repos: Vec::new(),
        })
        .collect::<Vec<_>>();
    let cache_bytes = manager.layout().total_cache_bytes()?;
    let mut snapshot = Snapshot {
        accounts,
        cache_bytes,
        ..Snapshot::default()
    };
    let path = settings.join("registry.toml");
    if path.is_file() {
        for registry in GlobalRegistryConfig::load_from(&path)?.registries {
            if registry.effective_type() != RegistryType::Spot {
                continue;
            }
            let Some(spot) = registry.spot.as_ref() else {
                continue;
            };
            let channel_label = crate::commands::tg_spot::info::cached_peer(&settings, &registry)
                .ok()
                .and_then(|(name, _)| name)
                .map(|name| label(&name))
                .unwrap_or_else(|| "—".into());
            let mode = if spot.carrier.is_some() {
                "raw"
            } else if spot.key_ref.is_some() {
                "encrypted"
            } else {
                "plain"
            };
            let depth = spot.effective_depth();
            // Do not display the endpoint: it may contain a private invite.
            let repo = Repo {
                name: registry.name,
                mode: mode.into(),
                enabled: registry.enabled,
                channel_label,
                public_source: share_source(spot.registry.url.as_deref(), spot.key_ref.is_some()),
                depth,
                account_alias: spot.account.clone(),
            };
            bind(&mut snapshot, repo);
        }
    }
    // This is a local IPC status request only; it never starts a daemon.
    if probe_daemon
        && settings.join("tg/private/daemon.json").is_file()
        && let Ok(client) = vibe_registry::spot::daemon::DaemonTelegramTransport::connect(&settings)
        && let Ok(status) = client.status()
    {
        snapshot.daemon = Daemon {
            running: true,
            pid: Some(status.pid),
            mode: Some(format!("{:?}", status.confirm_mode).to_ascii_lowercase()),
        };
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
