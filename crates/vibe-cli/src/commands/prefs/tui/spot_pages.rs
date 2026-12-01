//! Offline Spot inventory. Only local configuration and verified cached META are read.
use super::{
    form::default_body,
    registry::{BodyCtx, PageBody, PageDecl},
};
use std::path::Path;
use vibe_registry::spot::{accounts::AccountManager, manager::list_spot_repos, peers::CachedHead};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SpotInventoryView {
    Accounts(Vec<AccountCard>),
    Repos(Vec<RepoCard>),
    Packs(Vec<PackSummaryCard>),
    /// A fixed, public diagnostic, never an underlying filesystem or parser error.
    Error(String),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AccountCard {
    pub alias: String,
    pub display_name: String,
    pub is_default: bool,
    /// Presence on disk, not a live authentication check.
    pub session_present: bool,
    pub cache_bytes: u64,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RepoCard {
    pub name: String,
    pub enabled: bool,
    pub mode: &'static str,
    /// Public alias or default binding; never the internal account identifier.
    pub account: String,
    pub depth: u32,
    pub repo_id: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PackSummaryCard {
    pub name: String,
    pub generation: Option<u64>,
    pub cached_versions: usize,
    pub preview: Vec<String>,
}

pub(super) fn body(decl: &PageDecl, ctx: &BodyCtx<'_>) -> PageBody {
    default_body(decl, ctx)
}

/// Defence in depth for untrusted labels, including labels supplied to the renderer.
pub(super) fn visible(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let private = [
        "://",
        "t.me/",
        "telegram.me/",
        "tg:",
        "joinchat",
        "invite",
        "token",
        "secret",
        "password",
        "key=",
        "acct_",
    ]
    .iter()
    .any(|marker| lower.contains(marker));
    let suspicious = text
        .chars()
        .any(|c| c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        || text.split_whitespace().any(|w| {
            w.starts_with('+')
                || w.len() > 80
                || (w.len() >= 32 && w.bytes().all(|b| b.is_ascii_hexdigit()))
                || (w.len() >= 7 && w.bytes().all(|b| b.is_ascii_digit()))
        });
    if private || suspicious {
        "[redacted]".into()
    } else {
        text.chars().take(160).collect()
    }
}

/// Load once when opening or explicitly refreshing a page. No transport is constructed.
pub(crate) fn load(id: &str, root: &Path) -> SpotInventoryView {
    let manager = AccountManager::from_settings_dir(root);
    let accounts = if manager.layout().accounts_file().is_file() {
        match manager.list_accounts() {
            Ok(accounts) => accounts,
            Err(_) => return SpotInventoryView::Error("accounts".into()),
        }
    } else {
        Vec::new()
    };
    if id.ends_with(".accounts") {
        return SpotInventoryView::Accounts(
            accounts
                .into_iter()
                .map(|a| AccountCard {
                    alias: visible(&a.alias),
                    display_name: visible(&a.display_name),
                    is_default: a.is_default,
                    session_present: a.session_present,
                    cache_bytes: a.cache_bytes,
                })
                .collect(),
        );
    }
    let Ok(repos) = list_spot_repos(&root.join("registry.toml")) else {
        return SpotInventoryView::Error("repositories".into());
    };
    if id.ends_with(".repositories") {
        return SpotInventoryView::Repos(
            repos
                .into_iter()
                .map(|r| {
                    let binding = r.account.as_deref().unwrap_or("default");
                    let account = if binding == "default" {
                        "default".into()
                    } else {
                        accounts
                            .iter()
                            .find(|a| a.alias == binding || a.account_id == binding)
                            .map(|a| visible(&a.alias))
                            .unwrap_or_else(|| "unavailable".into())
                    };
                    RepoCard {
                        name: visible(&r.name),
                        enabled: r.enabled,
                        mode: if r.carrier.is_some() {
                            "spot:raw"
                        } else if r.key_ref.is_some() {
                            "spot:enc"
                        } else {
                            "spot:plain"
                        },
                        account,
                        depth: r.depth.unwrap_or(20),
                        repo_id: visible(r.repo_id.as_deref().unwrap_or("—")),
                    }
                })
                .collect(),
        );
    }
    let mut cards = Vec::new();
    for r in repos {
        let binding = r.account.as_deref().unwrap_or("default");
        let account = accounts.iter().find(|a| {
            if binding == "default" {
                a.is_default
            } else {
                a.alias == binding || a.account_id == binding
            }
        });
        let mut newest: Option<CachedHead> = None;
        if let Some(a) = account
            && let Some(repo) = r.repo_id.as_deref()
            && let Ok(dir) = manager.layout().account_cache_dir(&a.account_id)
            && let Ok(children) = std::fs::read_dir(dir)
        {
            for child in children.flatten() {
                // Do not follow symlinked cache directories or cache files.
                if !child.file_type().is_ok_and(|t| t.is_dir()) {
                    continue;
                }
                let path = child.path().join(if r.carrier.is_some() {
                    "raw-head.json"
                } else if r.key_ref.is_some() {
                    "head.json"
                } else {
                    "plain-head.json"
                });
                let Ok(meta) = std::fs::symlink_metadata(&path) else {
                    continue;
                };
                if !meta.is_file() || meta.len() > 8 * 1024 * 1024 {
                    continue;
                }
                if let Ok(head) = std::fs::read(path).and_then(|b| {
                    serde_json::from_slice::<CachedHead>(&b).map_err(std::io::Error::other)
                }) && head.snapshot.validate(Some(repo)).is_ok()
                    && newest
                        .as_ref()
                        .is_none_or(|old| head.snapshot.generation > old.snapshot.generation)
                {
                    newest = Some(head);
                }
            }
        }
        cards.push(PackSummaryCard {
            name: visible(&r.name),
            generation: newest.as_ref().map(|h| h.snapshot.generation),
            cached_versions: newest.as_ref().map_or(0, |h| h.snapshot.entries.len()),
            preview: newest.as_ref().map_or_else(Vec::new, |h| {
                h.snapshot
                    .entries
                    .iter()
                    .take(3)
                    .map(|e| {
                        format!(
                            "{}/{}@{}",
                            visible(&e.group),
                            visible(&e.name),
                            visible(&e.version)
                        )
                    })
                    .collect()
            }),
        });
    }
    SpotInventoryView::Packs(cards)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_inventory_is_offline_and_hides_internal_account_ids() {
        let root = tempfile::tempdir().unwrap();
        let repo = vibe_core::manifest::RegistrySection::new_spot(
            "cache-demo",
            vibe_core::spot::SpotRegistryConfig {
                carrier: None,
                registry: vibe_core::spot::SpotEndpointDecl {
                    r#type: Some(vibe_core::spot::SpotTransportKind::Telegram),
                    url: Some("https://t.me/+private-invite".into()),
                },
                data: None,
                depth: Some(5),
                account: Some("acct_1".into()),
                repo_id: Some("demo".into()),
                key_ref: None,
            },
        );
        vibe_registry::spot::manager::save_new_spot_entry(&root.path().join("registry.toml"), repo)
            .unwrap();
        let manager = AccountManager::from_settings_dir(root.path());
        std::fs::create_dir_all(manager.layout().private_dir()).unwrap();
        std::fs::write(manager.layout().accounts_file(), "schema=1\ndefault_account_id='acct_1'\n[[accounts]]\naccount_id='acct_1'\nalias='reader'\nuser_id='123456789'\ndisplay_name='Reader'\n").unwrap();
        let SpotInventoryView::Repos(rows) = load("vibe.prefs.spot.repositories", root.path())
        else {
            panic!("expected repositories");
        };
        assert_eq!(rows[0].depth, 5);
        assert_eq!(rows[0].account, "reader");
        assert_eq!(rows[0].mode, "spot:plain");
        let SpotInventoryView::Packs(rows) = load("vibe.prefs.spot.packages", root.path()) else {
            panic!("expected package summaries");
        };
        assert_eq!(rows[0].generation, None);
        assert_eq!(rows[0].cached_versions, 0);
        let view = load("vibe.prefs.spot.accounts", root.path());
        let text = format!("{view:?}");
        assert!(!text.contains("acct_1"));
        assert!(!text.contains("123456789"));
        assert!(!text.contains("private-invite"));
        assert!(text.contains("reader"));
        let cache = manager.layout().account_cache_dir("acct_1").unwrap();
        assert!(!cache.exists());
        let peer = cache.join("peer");
        std::fs::create_dir_all(&peer).unwrap();
        let snapshot = vibe_registry::spot::wire::SpotMetaSnapshot::empty("demo");
        let mut head = serde_json::json!({
            "peer": { "id": "peer", "kind": "private_channel", "title": "Private", "about": "", "username": null, "about_limit": 255 },
            "pointer": { "peer_id": "peer", "pub_id": "pub", "doc_sha256_prefix": "abcd", "part_count": 1 },
            "snapshot": snapshot, "doc_sha256": "abcd", "part_msg_ids": [1]
        });
        // Serialize a real typed cache, then make sure only the matching snapshot is used.
        head["snapshot"]["generation"] = serde_json::json!(4);
        head["snapshot"]["predecessor_doc_sha256"] = serde_json::json!("a".repeat(64));
        head["snapshot"]["entries"] = serde_json::json!([{
            "group": "group", "name": "pack", "version": "1.0.0", "pub_id": "pub",
            "kind": "package", "content_sha256": "a".repeat(64), "doc_sha256": "b".repeat(64),
            "part_count": 1, "part_locators": ["1"]
        }]);
        let parsed: CachedHead = serde_json::from_value(head.clone()).unwrap();
        std::fs::write(
            peer.join("plain-head.json"),
            serde_json::to_vec(&parsed).unwrap(),
        )
        .unwrap();
        let SpotInventoryView::Packs(rows) = load("vibe.prefs.spot.packages", root.path()) else {
            panic!("expected cached package summary");
        };
        assert_eq!(rows[0].generation, Some(4));
        assert_eq!(rows[0].cached_versions, 1);
        assert_eq!(rows[0].preview, ["group/pack@1.0.0"]);
        head["snapshot"]["repo_id"] = serde_json::json!("other");
        head["snapshot"]["generation"] = serde_json::json!(99);
        let wrong = cache.join("wrong-peer");
        std::fs::create_dir_all(&wrong).unwrap();
        std::fs::write(
            wrong.join("plain-head.json"),
            serde_json::to_vec(&head).unwrap(),
        )
        .unwrap();
        let SpotInventoryView::Packs(rows) = load("vibe.prefs.spot.packages", root.path()) else {
            panic!("expected cached package summary");
        };
        assert_eq!(rows[0].generation, Some(4));
    }

    #[test]
    fn empty_inventory_does_not_create_private_state() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(
            load("vibe.prefs.spot.accounts", root.path()),
            SpotInventoryView::Accounts(vec![])
        );
        assert_eq!(
            load("vibe.prefs.spot.repositories", root.path()),
            SpotInventoryView::Repos(vec![])
        );
        assert_eq!(
            load("vibe.prefs.spot.packages", root.path()),
            SpotInventoryView::Packs(vec![])
        );
        assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
    }

    #[test]
    fn untrusted_labels_are_redacted() {
        for value in [
            "https://t.me/+private",
            "token=private",
            "token: private",
            "1234567890",
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            "key=private",
            "acct_private",
            "+invite",
            "name\u{1b}[0m",
        ] {
            assert_eq!(visible(value), "[redacted]");
        }
    }
}
