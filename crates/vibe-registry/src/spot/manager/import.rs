//! Verify the selected repository head before persisting imported access data.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ACCESS");
use super::{SpotManagerError, SpotRepoSummary, list_spot_repos, save_new_spot_entry};
use crate::spot::{
    accounts::{AccountManager, LoginPrompt, PinnedAccount},
    peers::{
        JoinConsentPrompt, PeerConnectOptions, PeerConnectOutcome, connect_peer,
        parse_telegram_target, resolve_head,
    },
    transport::TelegramTransport,
    wire::SpotKey,
};
use std::path::Path;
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
    let access = crate::spot::access_source::read_local(access_file)?;
    let pinned = accounts.ensure_account_or_login(
        requested_account,
        interactive,
        login_prompt,
        transport,
    )?;
    enroll_access(
        accounts,
        registry_toml,
        alias,
        access,
        requested_account,
        interactive,
        &pinned,
        consent_prompt,
        transport,
    )
}
#[allow(clippy::too_many_arguments)]
pub fn import_spot_repo_from_source(
    accounts: &AccountManager,
    registry_toml: &Path,
    alias: &str,
    source: &str,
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
    let Some(link) = crate::spot::share_link::parse_telegram_message_link(source) else {
        return import_spot_repo(
            accounts,
            registry_toml,
            alias,
            Path::new(source),
            requested_account,
            interactive,
            login_prompt,
            consent_prompt,
            offline,
            transport,
        );
    };
    let pinned = accounts.ensure_account_or_login(
        requested_account,
        interactive,
        login_prompt,
        transport,
    )?;
    let access = crate::spot::access_source::fetch_access_file_from_message_link(
        &link,
        &pinned.session,
        transport,
    )?;
    enroll_access(
        accounts,
        registry_toml,
        alias,
        access,
        requested_account,
        interactive,
        &pinned,
        consent_prompt,
        transport,
    )
}
#[allow(clippy::too_many_arguments)]
fn enroll_access(
    accounts: &AccountManager,
    registry_toml: &Path,
    alias: &str,
    access: vibe_core::spot::SpotAccessFile,
    requested_account: Option<&str>,
    interactive: bool,
    pinned: &PinnedAccount,
    consent_prompt: &mut dyn JoinConsentPrompt,
    transport: &dyn TelegramTransport,
) -> Result<SpotRepoSummary, SpotManagerError> {
    let connect_url = access
        .invite
        .as_ref()
        .map(|s| s.0.as_str())
        .or(access.registry.url.as_deref())
        .ok_or_else(|| SpotManagerError::RegistryConfig("missing endpoint URL".into()))?;
    let target = parse_telegram_target(connect_url)?;
    let key = SpotKey::from_base64(&access.key_b64.0)?;
    let peer = match connect_peer(
        pinned,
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
        pinned,
        &peer.id,
        &access.repo_id,
        &key,
        Some(accounts.layout()),
        None,
        false,
        transport,
    )?;

    let mut imported = accounts.import_access_file_data(&access, alias)?;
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
