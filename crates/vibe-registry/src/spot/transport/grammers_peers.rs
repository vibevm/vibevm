//! Peer resolution, invite handling, chat creation, and peer/message helpers
//! for `GrammersTransport` (`PROP-086#SPOT-TRANSPORT`).

use grammers_client::Client;
use grammers_client::media::Media;
use grammers_client::peer::Peer;
use grammers_mtsender::InvocationError;
use grammers_tl_types as tl;

use super::flood::retry_flood_wait_async;
use super::grammers_session::{DecodedLivePeer, map_invocation_error};
use super::{
    AccountInfo, DEFAULT_ABOUT_LIMIT, DocumentId, DocumentMeta, InviteOutcome, PeerInfo, PeerKind,
    TelegramError, TelegramMessage,
};

pub(crate) fn user_to_account_info(user: &grammers_client::peer::User) -> AccountInfo {
    let name = user.full_name();
    let display_name = if name.trim().is_empty() {
        user.username().unwrap_or("telegram-user").to_string()
    } else {
        name
    };
    AccountInfo {
        username: user.username().map(str::to_owned),
        user_id: user.id().bare_id_unchecked().to_string(),
        display_name,
    }
}

pub(crate) fn map_message(msg: &grammers_client::message::Message) -> TelegramMessage {
    let document = match msg.media() {
        Some(Media::Document(doc)) => Some(DocumentMeta {
            doc_id: DocumentId(format!("msg:{}", msg.id())),
            filename: doc.name().unwrap_or("document.png").to_string(),
            mime_type: doc
                .mime_type()
                .unwrap_or("application/octet-stream")
                .to_string(),
            size_bytes: doc.size().unwrap_or(0),
        }),
        _ => None,
    };
    TelegramMessage {
        entities: msg
            .fmt_entities()
            .into_iter()
            .flatten()
            .filter_map(super::entities::from_wire)
            .collect(),
        local_msg_id: u64::try_from(msg.id()).unwrap_or(0),
        date_unix: msg.date().as_second(),
        text: msg.text().to_string(),
        document,
    }
}

pub(crate) async fn fetch_live_peer_info(
    client: &Client,
    decoded: DecodedLivePeer,
) -> Result<PeerInfo, TelegramError> {
    fetch_live_peer_info_inner(client, decoded, false).await
}
async fn fetch_joined_channel(
    client: &Client,
    decoded: DecodedLivePeer,
) -> Result<PeerInfo, TelegramError> {
    fetch_live_peer_info_inner(client, decoded, true).await
}
async fn fetch_live_peer_info_inner(
    client: &Client,
    decoded: DecodedLivePeer,
    joined_only: bool,
) -> Result<PeerInfo, TelegramError> {
    match decoded {
        DecodedLivePeer::Channel { id, access_hash } => {
            let full = client
                .invoke(&tl::functions::channels::GetFullChannel {
                    channel: tl::enums::InputChannel::Channel(tl::types::InputChannel {
                        channel_id: id,
                        access_hash,
                    }),
                })
                .await
                .map_err(|e| map_invocation_error("get_peer_info", e))?;
            let tl::enums::messages::ChatFull::Full(chat_full) = full;
            let about = extract_about(&chat_full.full_chat);
            let (title, username, megagroup) = chat_full
                .chats
                .into_iter()
                .find_map(|c| match c {
                    tl::enums::Chat::Channel(ch) if ch.id == id && (!joined_only || !ch.left) => {
                        Some((ch.title, ch.username, ch.megagroup))
                    }
                    _ => None,
                })
                .ok_or(TelegramError::NotFound)?;
            let kind = if megagroup {
                PeerKind::Supergroup
            } else if username.is_some() {
                PeerKind::PublicChannel
            } else {
                PeerKind::PrivateChannel
            };
            Ok(PeerInfo {
                id: decoded.to_peer_id(),
                kind,
                title,
                about,
                username,
                about_limit: DEFAULT_ABOUT_LIMIT,
            })
        }
        DecodedLivePeer::BasicChat { id } => {
            let full = client
                .invoke(&tl::functions::messages::GetFullChat { chat_id: id })
                .await
                .map_err(|e| map_invocation_error("get_peer_info", e))?;
            let tl::enums::messages::ChatFull::Full(chat_full) = full;
            let about = extract_about(&chat_full.full_chat);
            let title = chat_full
                .chats
                .into_iter()
                .find_map(|c| match c {
                    tl::enums::Chat::Chat(ch) if ch.id == id => Some(ch.title),
                    _ => None,
                })
                .ok_or(TelegramError::NotFound)?;
            Ok(PeerInfo {
                id: decoded.to_peer_id(),
                kind: PeerKind::BasicGroup,
                title,
                about,
                username: None,
                about_limit: DEFAULT_ABOUT_LIMIT,
            })
        }
    }
}

pub(crate) async fn resolve_channel_id_live(
    client: &Client,
    store: &super::GrammersSessionStore,
    channel_id: i64,
) -> Result<PeerInfo, TelegramError> {
    if channel_id <= 0 {
        return Err(TelegramError::NotFound);
    }
    use grammers_session::{Session, types::PeerId as GPeerId};
    if let Some(decoded) = store.cached_channel(channel_id)
        && let Ok(peer) = fetch_joined_channel(client, decoded).await
    {
        crate::spot::progress::emit(crate::spot::progress::Phase::CacheHit);
        store.remember(&peer)?;
        return Ok(peer);
    }
    let id = GPeerId::channel(channel_id).ok_or(TelegramError::NotFound)?;
    if let Some(info) = store
        .peer(id)
        .await
        .map_err(|_| TelegramError::Disconnected)?
        && let Some(auth) = info.auth()
    {
        let decoded = DecodedLivePeer::Channel {
            id: channel_id,
            access_hash: auth.hash(),
        };
        if let Ok(peer) = fetch_joined_channel(client, decoded).await {
            store.remember(&peer)?;
            return Ok(peer);
        }
    }
    let mut dialogs = client.iter_dialogs();
    let matched = first_dialog_match(
        async || {
            dialogs
                .next()
                .await
                .map_err(|e| map_invocation_error("resolve_channel_by_id", e))
        },
        |dialog| {
            let channel = match dialog.peer() {
                Peer::Channel(c) => &c.raw,
                Peer::Group(g) => match &g.raw {
                    tl::enums::Chat::Channel(c) => c,
                    tl::enums::Chat::Chat(c) => {
                        store.remember(&PeerInfo {
                            id: DecodedLivePeer::BasicChat { id: c.id }.to_peer_id(),
                            title: c.title.clone(),
                            kind: PeerKind::BasicGroup,
                            username: None,
                            about: String::new(),
                            about_limit: DEFAULT_ABOUT_LIMIT,
                        })?;
                        return Ok(None);
                    }
                    _ => return Ok(None),
                },
                _ => return Ok(None),
            };
            if !channel.left
                && let Some(access_hash) = channel.access_hash
            {
                let decoded = DecodedLivePeer::Channel {
                    id: channel.id,
                    access_hash,
                };
                store.remember(&PeerInfo {
                    id: decoded.to_peer_id(),
                    title: channel.title.clone(),
                    username: channel.username.clone(),
                    kind: if channel.megagroup {
                        PeerKind::Supergroup
                    } else if channel.username.is_some() {
                        PeerKind::PublicChannel
                    } else {
                        PeerKind::PrivateChannel
                    },
                    about: String::new(),
                    about_limit: DEFAULT_ABOUT_LIMIT,
                })?;
                if channel.id == channel_id {
                    return Ok(Some(decoded));
                }
            }
            Ok(None)
        },
    )
    .await?;
    fetch_joined_channel(client, matched.ok_or(TelegramError::NotMember)?).await
}

async fn read_peer_info(
    client: &Client,
    decoded: DecodedLivePeer,
) -> Result<PeerInfo, TelegramError> {
    retry_flood_wait_async(async || fetch_live_peer_info(client, decoded).await).await
}

pub(crate) async fn resolve_public_peer_live(
    client: &Client,
    username: &str,
) -> Result<PeerInfo, TelegramError> {
    let peer = retry_flood_wait_async(async || {
        client
            .resolve_username(username)
            .await
            .map_err(|e| map_invocation_error("resolve_public_peer", e))
    })
    .await?
    .ok_or(TelegramError::NotFound)?;
    let decoded = match peer {
        Peer::User(_) => return Err(TelegramError::UnsupportedDirectDialog),
        Peer::Channel(ch) => DecodedLivePeer::Channel {
            id: ch.raw.id,
            access_hash: ch.raw.access_hash.unwrap_or(0),
        },
        Peer::Group(grp) => match grp.raw {
            tl::enums::Chat::Channel(ch) => DecodedLivePeer::Channel {
                id: ch.id,
                access_hash: ch.access_hash.unwrap_or(0),
            },
            tl::enums::Chat::Chat(ch) => DecodedLivePeer::BasicChat { id: ch.id },
            _ => return Err(TelegramError::NotFound),
        },
        _ => return Err(TelegramError::NotFound),
    };
    read_peer_info(client, decoded).await
}

pub(crate) async fn check_or_join_invite_live(
    client: &Client,
    hash: String,
    join: bool,
) -> Result<InviteOutcome, TelegramError> {
    let checked = retry_flood_wait_async(async || {
        client
            .invoke(&tl::functions::messages::CheckChatInvite { hash: hash.clone() })
            .await
            .map_err(|e| map_invocation_error("check_or_join_invite", e))
    })
    .await?;
    match checked {
        tl::enums::ChatInvite::Already(a) => {
            let decoded = chat_to_decoded_peer(&a.chat)?;
            let info = read_peer_info(client, decoded).await?;
            Ok(InviteOutcome::AlreadyMember(info))
        }
        tl::enums::ChatInvite::Invite(inv) => {
            let kind = if inv.megagroup {
                PeerKind::Supergroup
            } else if inv.broadcast || inv.channel {
                PeerKind::PrivateChannel
            } else {
                PeerKind::BasicGroup
            };
            if !join {
                return Ok(InviteOutcome::NeedsJoinConsent {
                    title: inv.title,
                    kind,
                });
            }
            import_invite_live(client, hash).await
        }
        tl::enums::ChatInvite::Peek(peek) => {
            if !join {
                let decoded = chat_to_decoded_peer(&peek.chat)?;
                let info = read_peer_info(client, decoded).await?;
                return Ok(InviteOutcome::NeedsJoinConsent {
                    title: info.title,
                    kind: info.kind,
                });
            }
            import_invite_live(client, hash).await
        }
    }
}

async fn import_invite_live(client: &Client, hash: String) -> Result<InviteOutcome, TelegramError> {
    match client
        .invoke(&tl::functions::messages::ImportChatInvite { hash })
        .await
    {
        Ok(tl::enums::messages::ChatInviteJoinResult::Ok(ok)) => {
            let decoded = extract_peer_from_updates(&ok.updates)?;
            let info = read_peer_info(client, decoded).await?;
            Ok(InviteOutcome::Joined(info))
        }
        Ok(tl::enums::messages::ChatInviteJoinResult::WebView(_)) => Err(TelegramError::Internal(
            "Telegram invite requires interactive webview join".into(),
        )),
        Err(InvocationError::Rpc(rpc)) if rpc.name == "INVITE_REQUEST_SENT" => {
            Ok(InviteOutcome::PendingApproval)
        }
        Err(e) => Err(map_invocation_error("check_or_join_invite", e)),
    }
}

pub(crate) async fn create_peer_live(
    client: &Client,
    kind: PeerKind,
    title: String,
    about: String,
) -> Result<(PeerInfo, String), TelegramError> {
    let decoded = match kind {
        PeerKind::PublicChannel | PeerKind::PrivateChannel | PeerKind::Supergroup => {
            let updates = client
                .invoke(&tl::functions::channels::CreateChannel {
                    broadcast: matches!(kind, PeerKind::PublicChannel | PeerKind::PrivateChannel),
                    megagroup: matches!(kind, PeerKind::Supergroup),
                    for_import: false,
                    forum: false,
                    title,
                    about,
                    geo_point: None,
                    address: None,
                    ttl_period: None,
                })
                .await
                .map_err(|e| map_invocation_error("create_peer", e))?;
            extract_peer_from_updates(&updates)?
        }
        PeerKind::BasicGroup => {
            let res = client
                .invoke(&tl::functions::messages::CreateChat {
                    users: vec![tl::enums::InputUser::UserSelf],
                    title,
                    ttl_period: None,
                })
                .await
                .map_err(|e| map_invocation_error("create_peer", e))?;
            let tl::enums::messages::InvitedUsers::Users(invited) = res;
            let decoded = extract_peer_from_updates(&invited.updates)?;
            if !about.is_empty() {
                client
                    .invoke(&tl::functions::messages::EditChatAbout {
                        peer: decoded.to_input_peer(),
                        about,
                    })
                    .await
                    .map_err(|e| map_invocation_error("create_peer", e))?;
            }
            decoded
        }
        PeerKind::DirectDialog => return Err(TelegramError::UnsupportedDirectDialog),
    };
    let exported = client
        .invoke(&tl::functions::messages::ExportChatInvite {
            legacy_revoke_permanent: false,
            request_needed: false,
            peer: decoded.to_input_peer(),
            expire_date: None,
            usage_limit: None,
            title: None,
            subscription_pricing: None,
        })
        .await
        .map_err(|e| map_invocation_error("create_peer", e))?;
    let invite_hash = match exported {
        tl::enums::ExportedChatInvite::ChatInviteExported(inv) => inv
            .link
            .rsplit('/')
            .next()
            .unwrap_or("")
            .trim_start_matches('+')
            .to_string(),
        tl::enums::ExportedChatInvite::ChatInvitePublicJoinRequests => String::new(),
    };
    let info = fetch_live_peer_info(client, decoded).await?;
    Ok((info, invite_hash))
}

fn extract_about(full: &tl::enums::ChatFull) -> String {
    match full {
        tl::enums::ChatFull::ChannelFull(cf) => cf.about.clone(),
        tl::enums::ChatFull::Full(cf) => cf.about.clone(),
        tl::enums::ChatFull::CommunityFull(_) => String::new(),
    }
}

fn chat_to_decoded_peer(chat: &tl::enums::Chat) -> Result<DecodedLivePeer, TelegramError> {
    match chat {
        tl::enums::Chat::Channel(ch) => Ok(DecodedLivePeer::Channel {
            id: ch.id,
            access_hash: ch.access_hash.unwrap_or(0),
        }),
        tl::enums::Chat::Chat(ch) => Ok(DecodedLivePeer::BasicChat { id: ch.id }),
        _ => Err(TelegramError::NotFound),
    }
}

fn extract_peer_from_updates(
    updates: &tl::enums::Updates,
) -> Result<DecodedLivePeer, TelegramError> {
    let chats = match updates {
        tl::enums::Updates::Updates(u) => &u.chats,
        tl::enums::Updates::Combined(u) => &u.chats,
        _ => return Err(TelegramError::NotFound),
    };
    chats
        .iter()
        .find_map(|c| chat_to_decoded_peer(c).ok())
        .ok_or(TelegramError::NotFound)
}

async fn first_dialog_match<D, T>(
    mut next: impl AsyncFnMut() -> Result<Option<D>, TelegramError>,
    mut inspect: impl FnMut(D) -> Result<Option<T>, TelegramError>,
) -> Result<Option<T>, TelegramError> {
    let mut scanned = 0u64;
    while let Some(dialog) = next().await? {
        scanned += 1;
        if scanned == 1 || scanned.is_multiple_of(20) {
            crate::spot::progress::emit(crate::spot::progress::Phase::DialogScan(scanned));
        }
        if let Some(hit) = inspect(dialog)? {
            return Ok(Some(hit));
        }
    }
    Ok(None)
}
#[cfg(test)]
mod scan_tests {
    use super::*;
    #[test]
    fn never_requests_a_dialog_after_match() {
        let mut src = [1, 2, 3].into_iter();
        let mut seen = vec![];
        let rt = tokio::runtime::Runtime::new().unwrap();
        let result = rt
            .block_on(first_dialog_match(
                async || Ok(src.next()),
                |n| {
                    seen.push(n);
                    Ok((n == 2).then_some(n))
                },
            ))
            .unwrap();
        assert_eq!(result, Some(2));
        assert_eq!(seen, [1, 2]);
        assert_eq!(src.next(), Some(3));
    }
}
