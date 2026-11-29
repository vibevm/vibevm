//! Shared Spot repository CRUD library operations (`PROP-080#UI-REPO`, `#UI-CREATE`).

use std::path::Path;

use serde::{Deserialize, Serialize};
use vibe_core::GlobalRegistryConfig;
use vibe_core::manifest::{RegistrySection, RegistryType};
use vibe_core::spot::{SpotEndpointDecl, SpotRegistryConfig, SpotSecret, SpotTransportKind};

use crate::spot::accounts::{AccountManager, LoginPrompt, PinnedAccount};
use crate::spot::peers::{
    JoinConsentPrompt, PeerConnectOptions, PeerConnectOutcome, connect_peer, parse_head_pointer,
    parse_telegram_target, resolve_head, splice_head_pointer, strip_head_pointer,
};
use crate::spot::publish::{CreateRepoReport, CreateRepoRequest, create_spot_repo};
use crate::spot::route::infer_transport_kind;
use crate::spot::transport::{PeerId, PeerInfo, TelegramTransport};
use crate::spot::wire::SpotKey;

use super::SpotManagerError;

/// Static capability descriptor for the 2x2 Spot route pairs in 1.0.14.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotRoutePairStatus {
    pub registry: SpotTransportKind,
    pub data: SpotTransportKind,
    pub supported_in_1_0_14: bool,
    pub note: &'static str,
}

/// Enumerate all 4 route pairs so UI/CLI display the 3 future pairs visibly as unsupported.
pub fn supported_route_pairs() -> [SpotRoutePairStatus; 4] {
    [
        SpotRoutePairStatus {
            registry: SpotTransportKind::Telegram,
            data: SpotTransportKind::Telegram,
            supported_in_1_0_14: true,
            note: "Supported in 1.0.14 (same Telegram chat)",
        },
        SpotRoutePairStatus {
            registry: SpotTransportKind::Telegram,
            data: SpotTransportKind::Torrent,
            supported_in_1_0_14: false,
            note: "Planned for a future release (unsupported in 1.0.14)",
        },
        SpotRoutePairStatus {
            registry: SpotTransportKind::Torrent,
            data: SpotTransportKind::Telegram,
            supported_in_1_0_14: false,
            note: "Planned for a future release (unsupported in 1.0.14)",
        },
        SpotRoutePairStatus {
            registry: SpotTransportKind::Torrent,
            data: SpotTransportKind::Torrent,
            supported_in_1_0_14: false,
            note: "Planned for a future release (unsupported in 1.0.14)",
        },
    ]
}

/// Read-only inspection view of one declared Spot `[[registry]]` entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotRepoSummary {
    pub name: String,
    pub enabled: bool,
    pub order_index: usize,
    pub repo_id: Option<String>,
    pub key_ref: Option<String>,
    pub account: Option<String>,
    pub depth: Option<u32>,
    pub registry: SpotEndpointDecl,
    pub data: Option<SpotEndpointDecl>,
    pub inferred_registry_type: Option<SpotTransportKind>,
    pub inferred_data_type: Option<SpotTransportKind>,
    pub route_supported: bool,
}

/// Targeted patch editing ONLY the selected Spot entry in `registry.toml`.
#[derive(Debug, Clone, Default)]
pub struct SpotRepoLocalPatch {
    pub enabled: Option<bool>,
    /// `Some(Some(acc))` sets explicit account; `Some(None)` clears to follow `default`.
    pub account: Option<Option<String>>,
    /// `Some(Some(n))` sets explicit depth; `Some(None)` resets to omitted default (20).
    pub depth: Option<Option<u32>>,
    pub registry: Option<SpotEndpointDecl>,
    pub data: Option<Option<SpotEndpointDecl>>,
}

/// Explicit destructive confirmation token for deleting a remote Telegram chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DestructiveChatConfirmation {
    pub target_peer_id: PeerId,
    pub acknowledged_consequences: bool,
}

fn load_registry_config(path: &Path) -> Result<GlobalRegistryConfig, SpotManagerError> {
    if !path.is_file() {
        return Ok(GlobalRegistryConfig::default());
    }
    GlobalRegistryConfig::load_from(path)
        .map_err(|e| SpotManagerError::RegistryConfig(e.to_string()))
}

fn save_registry_config(path: &Path, cfg: &GlobalRegistryConfig) -> Result<(), SpotManagerError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| SpotManagerError::RegistryConfig(e.to_string()))?;
    }
    cfg.write_to(path)
        .map_err(|e| SpotManagerError::RegistryConfig(e.to_string()))
}

fn summarize_entry(order_index: usize, reg: &RegistrySection) -> Option<SpotRepoSummary> {
    if reg.r#type != Some(RegistryType::Spot) {
        return None;
    }
    let spot = reg.spot.as_ref()?;
    let reg_url = spot.registry.url.as_deref().unwrap_or("");
    let reg_kind = spot
        .registry
        .r#type
        .or_else(|| infer_transport_kind(reg_url))
        .or_else(|| {
            reg_url
                .starts_with("spot-ref://telegram/")
                .then_some(SpotTransportKind::Telegram)
        });
    let data_url = spot
        .data
        .as_ref()
        .and_then(|d| d.url.as_deref())
        .unwrap_or(reg_url);
    let data_kind = spot
        .data
        .as_ref()
        .and_then(|d| d.r#type)
        .or_else(|| infer_transport_kind(data_url))
        .or_else(|| {
            data_url
                .starts_with("spot-ref://telegram/")
                .then_some(SpotTransportKind::Telegram)
        })
        .or((data_url == reg_url).then_some(reg_kind).flatten());
    let route_supported = matches!(
        (reg_kind, data_kind),
        (
            Some(SpotTransportKind::Telegram),
            Some(SpotTransportKind::Telegram)
        )
    );
    Some(SpotRepoSummary {
        name: reg.name.clone(),
        enabled: reg.enabled,
        order_index,
        repo_id: spot.repo_id.clone(),
        key_ref: spot.key_ref.clone(),
        account: spot.account.clone(),
        depth: spot.depth,
        registry: spot.registry.clone(),
        data: spot.data.clone(),
        inferred_registry_type: reg_kind,
        inferred_data_type: data_kind,
        route_supported,
    })
}

/// List all declared Spot repositories from `registry.toml` in exact configured order.
pub fn list_spot_repos(registry_toml: &Path) -> Result<Vec<SpotRepoSummary>, SpotManagerError> {
    let cfg = load_registry_config(registry_toml)?;
    Ok(cfg
        .registries
        .iter()
        .enumerate()
        .filter_map(|(i, r)| summarize_entry(i, r))
        .collect())
}

/// Append a new Spot `[[registry]]` entry preserving all unrelated entries and ordering.
pub fn save_new_spot_entry(
    registry_toml: &Path,
    entry: RegistrySection,
) -> Result<(), SpotManagerError> {
    let mut cfg = load_registry_config(registry_toml)?;
    if cfg.registries.iter().any(|r| r.name == entry.name) {
        return Err(SpotManagerError::RepoAlreadyExists { name: entry.name });
    }
    cfg.registries.push(entry);
    save_registry_config(registry_toml, &cfg)
}

/// Update ONLY the selected Spot `[[registry]]` entry in `registry.toml`,
/// preserving all other entries, their order, and unrelated configuration!
pub fn update_spot_local_entry(
    registry_toml: &Path,
    name: &str,
    patch: &SpotRepoLocalPatch,
) -> Result<RegistrySection, SpotManagerError> {
    let mut cfg = load_registry_config(registry_toml)?;
    let Some(reg) = cfg
        .registries
        .iter_mut()
        .find(|r| r.name == name && r.r#type == Some(RegistryType::Spot))
    else {
        return Err(SpotManagerError::RepoNotFound {
            name: name.to_string(),
        });
    };
    if let Some(enabled) = patch.enabled {
        reg.enabled = enabled;
    }
    let spot = reg
        .spot
        .as_mut()
        .ok_or_else(|| SpotManagerError::RepoNotFound {
            name: name.to_string(),
        })?;
    if let Some(account) = &patch.account {
        spot.account = account.clone();
    }
    if let Some(depth) = &patch.depth {
        spot.depth = *depth;
    }
    if let Some(registry_ep) = &patch.registry {
        spot.registry = registry_ep.clone();
    }
    if let Some(data_ep) = &patch.data {
        spot.data = data_ep.clone();
    }
    let updated = reg.clone();
    save_registry_config(registry_toml, &cfg)?;
    Ok(updated)
}

/// Forget a Spot repository locally WITHOUT contacting Telegram or modifying the remote chat.
/// Preserves all unrelated entries and their order in `registry.toml`.
pub fn forget_spot_repo_local(registry_toml: &Path, name: &str) -> Result<bool, SpotManagerError> {
    let mut cfg = load_registry_config(registry_toml)?;
    let before = cfg.registries.len();
    cfg.registries
        .retain(|r| !(r.name == name && r.r#type == Some(RegistryType::Spot)));
    let removed = cfg.registries.len() != before;
    if removed {
        save_registry_config(registry_toml, &cfg)?;
    }
    Ok(removed)
}

/// Create a brand-new remote Spot repository (offering interactive login if needed) and save
/// its secret-free `[[registry]]` entry into `registry.toml`.
#[allow(clippy::too_many_arguments)]
pub fn create_and_enroll_spot_repo(
    accounts: &AccountManager,
    registry_toml: &Path,
    req: &CreateRepoRequest,
    requested_account: Option<&str>,
    interactive: bool,
    login_prompt: &mut dyn LoginPrompt,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<CreateRepoReport, SpotManagerError> {
    if offline {
        return Err(SpotManagerError::OfflineWriteForbidden);
    }
    let pinned = accounts.ensure_account_or_login(
        requested_account,
        interactive,
        login_prompt,
        transport,
    )?;
    let mut report = create_spot_repo(accounts, &pinned, req, false, transport)?;
    if let Some(explicit) = requested_account
        && explicit != "default"
        && let Some(spot) = report.registry_entry.spot.as_mut()
    {
        spot.account = Some(explicit.to_string());
    }
    save_new_spot_entry(registry_toml, report.registry_entry.clone())?;
    Ok(report)
}

/// Connect to an EXISTING Spot repository by Telegram link + separately supplied key.
/// NEVER creates a chat, key, or META snapshot. Cancellation leaves zero local repo.
#[allow(clippy::too_many_arguments)]
pub fn add_existing_spot_by_link_and_key(
    accounts: &AccountManager,
    registry_toml: &Path,
    alias: &str,
    telegram_url: &str,
    repo_id: &str,
    key_b64: SpotSecret,
    requested_account: Option<&str>,
    depth: Option<u32>,
    interactive: bool,
    login_prompt: &mut dyn LoginPrompt,
    consent_prompt: &mut dyn JoinConsentPrompt,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<SpotRepoSummary, SpotManagerError> {
    if offline {
        return Err(SpotManagerError::OfflineWriteForbidden);
    }
    let pinned = accounts.ensure_account_or_login(
        requested_account,
        interactive,
        login_prompt,
        transport,
    )?;
    let key = SpotKey::from_base64(&key_b64.0)?;
    let target = parse_telegram_target(telegram_url)?;
    let peer = match connect_peer(
        &pinned,
        &target,
        &PeerConnectOptions {
            expected_peer_id: None,
            interactive,
            offline: false,
        },
        consent_prompt,
        transport,
    )? {
        PeerConnectOutcome::Connected { peer, .. } => peer,
        PeerConnectOutcome::PendingApproval => {
            return Err(SpotManagerError::Peer(
                crate::spot::peers::SpotPeerError::InvitePendingApproval,
            ));
        }
    };
    // Verify existing head BEFORE saving any local key or registry entry!
    let _head = resolve_head(
        &pinned,
        &peer.id,
        repo_id,
        &key,
        Some(accounts.layout()),
        None,
        false,
        transport,
    )?;

    let is_private_invite = matches!(
        target,
        crate::spot::peers::TelegramTarget::PrivateInviteHash(_)
    );
    let stored_invite = is_private_invite.then(|| SpotSecret(telegram_url.to_string()));
    let key_record = accounts.store_repo_key(repo_id, key_b64, stored_invite)?;
    let locator = if is_private_invite {
        format!("spot-ref://telegram/{repo_id}")
    } else {
        telegram_url.to_string()
    };
    let entry = RegistrySection::new_spot(
        alias,
        SpotRegistryConfig {
            registry: SpotEndpointDecl {
                r#type: Some(SpotTransportKind::Telegram),
                url: Some(locator),
            },
            data: None,
            depth,
            account: requested_account
                .filter(|a| *a != "default")
                .map(str::to_string),
            repo_id: Some(repo_id.to_string()),
            key_ref: Some(key_record.key_ref),
        },
    );
    save_new_spot_entry(registry_toml, entry)?;
    list_spot_repos(registry_toml)?
        .into_iter()
        .find(|r| r.name == alias)
        .ok_or_else(|| SpotManagerError::RepoNotFound {
            name: alias.to_string(),
        })
}

/// Import a `SpotAccessFile`, connect (joining with consent if needed), verify existing head,
/// and enroll into `registry.toml`. NEVER creates a chat, key, or META.
#[allow(clippy::too_many_arguments)]
pub fn import_spot_repo(
    accounts: &AccountManager,
    registry_toml: &Path,
    alias: &str,
    access_file: &Path,
    requested_account: Option<&str>,
    interactive: bool,
    login_prompt: &mut dyn LoginPrompt,
    consent_prompt: &mut dyn JoinConsentPrompt,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<SpotRepoSummary, SpotManagerError> {
    if offline {
        return Err(SpotManagerError::OfflineWriteForbidden);
    }
    let pinned = accounts.ensure_account_or_login(
        requested_account,
        interactive,
        login_prompt,
        transport,
    )?;
    // Validate access file strictly before writing key or registry entry!
    let raw = std::fs::read_to_string(access_file)
        .map_err(|e| SpotManagerError::RegistryConfig(e.to_string()))?;
    let access: vibe_core::spot::SpotAccessFile = serde_json::from_str(&raw).map_err(|_| {
        SpotManagerError::Account(crate::spot::accounts::SpotAccountError::InvalidAccessFile(
            "invalid or unsupported Spot access file".into(),
        ))
    })?;
    let connect_url = access
        .invite
        .as_ref()
        .map(|s| s.0.as_str())
        .or(access.registry.url.as_deref())
        .ok_or_else(|| SpotManagerError::RegistryConfig("missing endpoint URL".into()))?;
    let target = parse_telegram_target(connect_url)?;
    let key = SpotKey::from_base64(&access.key_b64.0)?;
    let peer = match connect_peer(
        &pinned,
        &target,
        &PeerConnectOptions {
            expected_peer_id: None,
            interactive,
            offline: false,
        },
        consent_prompt,
        transport,
    )? {
        PeerConnectOutcome::Connected { peer, .. } => peer,
        PeerConnectOutcome::PendingApproval => {
            return Err(SpotManagerError::Peer(
                crate::spot::peers::SpotPeerError::InvitePendingApproval,
            ));
        }
    };
    let _head = resolve_head(
        &pinned,
        &peer.id,
        &access.repo_id,
        &key,
        Some(accounts.layout()),
        None,
        false,
        transport,
    )?;

    let mut imported = accounts.import_access_file(access_file, alias)?;
    if let Some(explicit) = requested_account
        && explicit != "default"
        && let Some(spot) = imported.registry_entry.spot.as_mut()
    {
        spot.account = Some(explicit.to_string());
    }
    save_new_spot_entry(registry_toml, imported.registry_entry)?;
    list_spot_repos(registry_toml)?
        .into_iter()
        .find(|r| r.name == alias)
        .ok_or_else(|| SpotManagerError::RepoNotFound {
            name: alias.to_string(),
        })
}

/// Update Telegram chat title and/or human description while PRESERVING the active
/// `[vibe-spot:v1 ...]` head pointer inside `about`.
pub fn update_remote_peer_metadata(
    account: &PinnedAccount,
    peer_id: &PeerId,
    new_title: Option<&str>,
    new_user_about: Option<&str>,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<PeerInfo, SpotManagerError> {
    if offline {
        return Err(SpotManagerError::OfflineWriteForbidden);
    }
    if let Some(title) = new_title {
        transport.edit_peer_title(&account.session, peer_id, title)?;
    }
    if let Some(user_bio) = new_user_about {
        let current = transport.get_peer_info(&account.session, peer_id)?;
        let updated = match parse_head_pointer(&current.about, peer_id) {
            Ok(pointer) => splice_head_pointer(user_bio, &pointer, current.about_limit)?,
            Err(_) => user_bio.to_string(),
        };
        transport.edit_peer_about(&account.session, peer_id, &updated)?;
    }
    Ok(transport.get_peer_info(&account.session, peer_id)?)
}

/// Disable Spot on a shared Telegram chat by removing ONLY the confirmed `[vibe-spot:v1 ...]`
/// pointer from `about`, preserving unrelated bio text, all chat messages, and the chat itself.
pub fn disable_spot_on_shared_chat(
    account: &PinnedAccount,
    peer_id: &PeerId,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<PeerInfo, SpotManagerError> {
    if offline {
        return Err(SpotManagerError::OfflineWriteForbidden);
    }
    let current = transport.get_peer_info(&account.session, peer_id)?;
    let _confirmed = parse_head_pointer(&current.about, peer_id)?;
    let stripped = strip_head_pointer(&current.about)?;
    transport.edit_peer_about(&account.session, peer_id, &stripped)?;
    Ok(transport.get_peer_info(&account.session, peer_id)?)
}

/// Separately labelled destructive action: delete the remote Telegram channel/group itself.
/// Requires exact confirmation matching `peer_id`; Telegram's refusal is NEVER treated as success.
pub fn delete_remote_spot_chat(
    account: &PinnedAccount,
    peer_id: &PeerId,
    confirmation: &DestructiveChatConfirmation,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<(), SpotManagerError> {
    if offline {
        return Err(SpotManagerError::OfflineWriteForbidden);
    }
    if !confirmation.acknowledged_consequences || confirmation.target_peer_id != *peer_id {
        return Err(SpotManagerError::ConfirmationMismatch {
            expected_peer_id: peer_id.0.clone(),
        });
    }
    transport.delete_peer(&account.session, peer_id)?;
    Ok(())
}
