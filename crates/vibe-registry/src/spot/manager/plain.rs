//! Plain repositories rely on Telegram chat publishing rights, not a shared encryption key.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#UI-CREATE");
use super::{SpotManagerError, save_new_spot_entry};
use crate::spot::accounts::{AccountManager, LoginPrompt};
use crate::spot::peers::{
    JoinConsentPrompt, PeerConnectOptions, PeerConnectOutcome, SpotPeerError, TelegramTarget,
    connect_peer, discover_plain_head, parse_telegram_target,
};
use crate::spot::publish::{CreateRepoReport, CreateRepoRequest};
use crate::spot::transport::TelegramTransport;
use crate::spot::wire::{SpotWireError, VBSP_SUITE_CHACHA20_POLY1305};
use std::path::Path;
use vibe_core::manifest::RegistrySection;
use vibe_core::spot::{SpotEndpointDecl, SpotRegistryConfig, SpotTransportKind};

#[allow(clippy::too_many_arguments)]
pub fn create_plain_spot_repo(
    accounts: &AccountManager,
    path: &Path,
    req: &CreateRepoRequest,
    requested_account: Option<&str>,
    interactive: bool,
    login: &mut dyn LoginPrompt,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<CreateRepoReport, SpotManagerError> {
    create_unencrypted_spot_repo(
        accounts,
        path,
        req,
        requested_account,
        interactive,
        login,
        offline,
        transport,
        false,
    )
}
#[allow(clippy::too_many_arguments)]
pub fn create_unencrypted_spot_repo(
    accounts: &AccountManager,
    path: &Path,
    req: &CreateRepoRequest,
    requested_account: Option<&str>,
    interactive: bool,
    login: &mut dyn LoginPrompt,
    offline: bool,
    transport: &dyn TelegramTransport,
    raw: bool,
) -> Result<CreateRepoReport, SpotManagerError> {
    if offline {
        return Err(SpotManagerError::OfflineWriteForbidden);
    }
    if req.export_access_to.is_some() {
        return Err(SpotManagerError::RegistryConfig(
            "plain repositories have no access file; share the chat link instead".into(),
        ));
    }
    let pinned =
        accounts.ensure_account_or_login(requested_account, interactive, login, transport)?;
    let mut report = req.create_plain(accounts, &pinned, raw, offline, transport)?;
    if let Some(s) = report.registry_entry.spot.as_mut() {
        s.account = requested_account.map(str::to_owned);
    }
    save_new_spot_entry(path, report.registry_entry.clone())?;
    Ok(report)
}
#[allow(clippy::too_many_arguments)]
pub fn add_plain_spot_repo_by_link(
    accounts: &AccountManager,
    path: &Path,
    alias: &str,
    link: &str,
    requested_account: Option<&str>,
    interactive: bool,
    login: &mut dyn LoginPrompt,
    consent: &mut dyn JoinConsentPrompt,
    offline: bool,
    transport: &dyn TelegramTransport,
) -> Result<RegistrySection, SpotManagerError> {
    add_unencrypted_repo_by_link(
        accounts,
        path,
        alias,
        link,
        requested_account,
        interactive,
        login,
        consent,
        offline,
        transport,
        false,
    )
}
#[allow(clippy::too_many_arguments)]
pub fn add_unencrypted_repo_by_link(
    accounts: &AccountManager,
    path: &Path,
    alias: &str,
    link: &str,
    requested_account: Option<&str>,
    interactive: bool,
    login: &mut dyn LoginPrompt,
    consent: &mut dyn JoinConsentPrompt,
    offline: bool,
    transport: &dyn TelegramTransport,
    strict_raw: bool,
) -> Result<RegistrySection, SpotManagerError> {
    if offline {
        return Err(SpotManagerError::OfflineWriteForbidden);
    }
    let target = parse_telegram_target(link)?;
    if super::list_spot_repos(path)?
        .iter()
        .any(|r| r.name == alias)
    {
        return Err(SpotManagerError::RepoAlreadyExists { name: alias.into() });
    }
    let account =
        accounts.ensure_account_or_login(requested_account, interactive, login, transport)?;
    let PeerConnectOutcome::Connected { peer, .. } = connect_peer(
        &account,
        &target,
        &PeerConnectOptions {
            interactive,
            ..Default::default()
        },
        consent,
        transport,
    )?
    else {
        return Err(SpotPeerError::InvitePendingApproval.into());
    };
    let ptr = crate::spot::peers::parse_head_pointer(&peer.about, &peer.id)?;
    let raw = crate::spot::peers::raw::head(&account, &peer, &ptr, None, transport);
    let is_raw = raw.is_ok();
    let head = if strict_raw || is_raw {
        raw?.0
    } else {
        match discover_plain_head(&account, &peer, transport) {
            Ok(head) => head,
            Err(SpotPeerError::Wire(SpotWireError::UnsupportedSuite(
                VBSP_SUITE_CHACHA20_POLY1305,
            ))) => {
                return Err(SpotManagerError::RegistryConfig(
                "encrypted Spot repository; obtain its access file and use vibe tg spot import <name> <access_file>".into(),
            ));
            }
            Err(error) => return Err(error.into()),
        }
    };
    let repo = head.repo_id;
    let url = match target {
        TelegramTarget::PublicUsername(u) => format!("https://t.me/{u}"),
        TelegramTarget::PrivateChannelId(id) => format!("https://t.me/c/{id}"),
        TelegramTarget::PrivateInviteHash(hash) => {
            accounts
                .layout()
                .store_plain_invite(alias, &repo, &format!("https://t.me/+{hash}"))?;
            crate::spot::spot_telegram_locator(&repo)
        }
        TelegramTarget::KnownPeerId(_) => return Err(SpotPeerError::InvalidTelegramTarget.into()),
    };
    let entry = RegistrySection::new_spot(
        alias,
        SpotRegistryConfig {
            carrier: is_raw.then_some(vibe_core::spot::SpotCarrier::Raw),
            registry: SpotEndpointDecl {
                r#type: Some(SpotTransportKind::Telegram),
                url: Some(url),
            },
            repo_id: Some(repo),
            key_ref: None,
            depth: None,
            data: None,
            account: requested_account.map(str::to_owned),
        },
    );
    save_new_spot_entry(path, entry.clone())?;
    Ok(entry)
}
