//! Prepare remote identities before committing local credentials.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#REPO-PROVIDER-PACKAGES");
use super::{RepoSpotOnline, Undo, invalid};
use crate::{
    RegistryError,
    spot::{
        accounts::{AccountManager, SpotStorageLayout},
        peers::{self, PeerConnectOptions, PeerConnectOutcome, TelegramTarget},
        wire::SpotKey,
    },
};
use std::path::Path;
use vibe_core::{
    manifest::{RegistrySection, RegistryType, RepoEntryDecl},
    spot::{SpotAccessFile, SpotCarrier, SpotEndpointDecl, SpotRegistryConfig, SpotTransportKind},
};
pub(super) enum Prepared {
    Row(RegistrySection, Option<String>),
    Encrypted(SpotAccessFile, Option<String>),
}
pub(super) fn prepare(
    settings: &Path,
    stage: &Path,
    d: &RepoEntryDecl,
    online: Option<&mut RepoSpotOnline<'_>>,
) -> Result<Prepared, RegistryError> {
    if d.registry_type != RegistryType::Spot {
        let mut r = RegistrySection::new(
            &d.alias,
            d.url
                .as_deref()
                .ok_or_else(|| invalid("missing repository URL"))?,
        );
        r.r#type = Some(d.registry_type);
        r.index_url = d.index_url.clone();
        return Ok(Prepared::Row(r, None));
    }
    let online = online.ok_or_else(|| invalid("Spot requires online verification"))?;
    let accounts = AccountManager::for_transport(settings, online.transport);
    let acct = accounts
        .resolve_account_for_op(online.account_alias)
        .map_err(|_| invalid("log in to the selected Telegram account first"))?;
    online
        .transport
        .bind_account_session(&acct.session, &acct.account_id)
        .map_err(|_| invalid("cannot bind selected Telegram session"))?;
    let access = d
        .access_file
        .as_ref()
        .map(|f| crate::vibepkg::access(stage, f))
        .transpose()?;
    let fail = || invalid("invalid Spot endpoint, consent or repository head");
    let url = if let Some(a) = &access {
        if d.repo_id.as_ref().is_some_and(|id| id != &a.repo_id) {
            return Err(fail());
        }
        a.invite
            .as_ref()
            .map(|i| i.0.as_str())
            .or(a.registry.url.as_deref())
    } else {
        d.url.as_deref()
    }
    .ok_or_else(fail)?;
    let target = peers::parse_telegram_target(url).map_err(|_| fail())?;
    let PeerConnectOutcome::Connected { peer, .. } = peers::connect_peer(
        &acct,
        &target,
        &PeerConnectOptions {
            interactive: true,
            ..Default::default()
        },
        online.join_consent,
        online.transport,
    )
    .map_err(|_| fail())?
    else {
        return Err(fail());
    };
    let account = online
        .account_alias
        .filter(|a| *a != "default")
        .map(str::to_owned);
    if let Some(mut a) = access {
        let key = SpotKey::from_base64(&a.key_b64.0).map_err(|_| fail())?;
        peers::resolve_head(
            &acct,
            &peer.id,
            &a.repo_id,
            &key,
            None,
            None,
            false,
            online.transport,
        )
        .map_err(|_| fail())?;
        a.depth = d.depth.or(a.depth);
        return Ok(Prepared::Encrypted(a, account));
    }
    let ptr = peers::parse_head_pointer(&peer.about, &peer.id).map_err(|_| fail())?;
    let raw = peers::raw::head(&acct, &peer, &ptr, None, online.transport);
    let (repo, carrier) = match raw {
        Ok((h, _, _)) => (h.repo_id, Some(SpotCarrier::Raw)),
        Err(_) if d.carrier.is_none() => (
            peers::discover_plain_head(&acct, &peer, online.transport)
                .map_err(|_| fail())?
                .repo_id,
            None,
        ),
        Err(_) => return Err(fail()),
    };
    if d.repo_id.as_ref().is_some_and(|id| id != &repo) {
        return Err(fail());
    }
    let (url, invite) = match target {
        TelegramTarget::PrivateInviteHash(h) => (
            crate::spot::spot_telegram_locator(&repo),
            Some(format!("https://t.me/+{h}")),
        ),
        TelegramTarget::PublicUsername(n) => (format!("https://t.me/{n}"), None),
        TelegramTarget::PrivateChannelId(n) => (format!("https://t.me/c/{n}"), None),
        _ => return Err(fail()),
    };
    Ok(Prepared::Row(
        RegistrySection::new_spot(
            &d.alias,
            SpotRegistryConfig {
                carrier,
                registry: SpotEndpointDecl {
                    r#type: Some(SpotTransportKind::Telegram),
                    url: Some(url),
                },
                data: None,
                repo_id: Some(repo),
                depth: d.depth,
                account,
                key_ref: None,
            },
        ),
        invite,
    ))
}
impl Prepared {
    pub(super) fn persist(
        self,
        settings: &Path,
        d: &RepoEntryDecl,
        undo: &mut Undo<'_>,
    ) -> Result<(RegistrySection, bool), RegistryError> {
        match self {
            Self::Encrypted(a, account) => {
                let imported = AccountManager::from_settings_dir(settings)
                    .import_access_file_data(&a, &d.alias)
                    .map_err(|_| invalid("cannot store verified Spot credentials"))?;
                undo.keys.push(imported.key_ref);
                let mut row = imported.registry_entry;
                row.spot
                    .as_mut()
                    .ok_or_else(|| invalid("verified import did not produce a Spot row"))?
                    .account = account;
                Ok((row, false))
            }
            Self::Row(r, invite) => {
                if let Some(invite) = invite {
                    let layout = SpotStorageLayout::from_settings_dir(settings);
                    let repo = r
                        .spot
                        .as_ref()
                        .and_then(|s| s.repo_id.as_deref())
                        .ok_or_else(|| invalid("missing plain repository identity"))?;
                    undo.before_locator(&d.alias, repo)?;
                    layout
                        .store_plain_invite(&d.alias, repo, &invite)
                        .map_err(|_| invalid("cannot store private Spot locator"))?;
                    Ok((r, true))
                } else {
                    Ok((r, false))
                }
            }
        }
    }
}
