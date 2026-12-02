//! Live Telegram MTProto user-client adapter implementing `TelegramTransport`
//! over `grammers-client` 0.12 (`PROP-086#SPOT-TRANSPORT`, `PROP-088#TG-ACCOUNT`).
//!
//! Contains ZERO Spot wire/protocol/catalog/redirect/recovery logic — only the
//! narrow Telegram primitives shared with `MockTelegramServer`.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-TRANSPORT");
use super::flood::retry_flood_wait_async;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use grammers_client::Client;
use grammers_client::client::{PasswordToken, SignInError};
use grammers_client::message::InputMessage;
use grammers_mtsender::SenderPool;
use grammers_tl_types as tl;
use tokio::runtime::Runtime;
use tokio::task::JoinHandle;

use super::grammers_peers::{
    check_or_join_invite_live, create_peer_live, fetch_live_peer_info, map_message,
    resolve_public_peer_live, user_to_account_info,
};
use super::grammers_session::{
    DecodedLivePeer, GrammersApiConfig, GrammersSessionStore, map_invocation_error,
};
use super::{
    AccountInfo, AuthChallenge, DEFAULT_ABOUT_LIMIT, DeleteOutcome, DocumentId, HistoryPage,
    InviteOutcome, LoginChallengeId, MessageRef, PeerId, PeerInfo, PeerKind, SessionToken,
    TelegramError, TelegramMessage, TelegramTransport,
};

use super::{QrLoginChallengeId, QrLoginState, QrLoginToken};
#[path = "grammers_phone.rs"]
mod phone;
#[path = "grammers_pool.rs"]
mod pool;
#[path = "grammers_qr.rs"]
mod qr;
struct PendingLogin {
    store: Arc<GrammersSessionStore>,
    client: Client,
    runner: JoinHandle<()>,
    phone: String,
    code_hash: String,
    password_token: Option<PasswordToken>,
}

/// Live MTProto user-client adapter backed by `grammers-client`.
pub struct GrammersTransport {
    sessions: Mutex<HashMap<[u8; 32], Arc<pool::PooledLiveSession>>>,
    bindings: Mutex<HashMap<[u8; 32], String>>,
    cache: Option<Arc<dyn super::PeerCacheStorage>>,
    api: GrammersApiConfig,
    runtime: Runtime,
    pending_qr: Mutex<HashMap<QrLoginChallengeId, qr::Pending>>,
    pending_logins: Mutex<HashMap<LoginChallengeId, PendingLogin>>,
}

impl GrammersTransport {
    pub fn new(api: GrammersApiConfig) -> Result<Self, TelegramError> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| TelegramError::Internal(format!("creating async runtime: {e}")))?;
        Ok(Self {
            api,
            runtime,
            sessions: Mutex::default(),
            bindings: Mutex::default(),
            cache: None,
            pending_qr: Mutex::default(),
            pending_logins: Mutex::new(HashMap::new()),
        })
    }
}

fn random_challenge_id() -> Result<LoginChallengeId, TelegramError> {
    let mut raw = [0u8; 8];
    getrandom::fill(&mut raw)
        .map_err(|e| TelegramError::Internal(format!("random challenge error: {e}")))?;
    let mut out = String::from("glc_");
    for b in raw {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    Ok(LoginChallengeId(out))
}

impl TelegramTransport for GrammersTransport {
    fn start_login(&self, phone: &str) -> Result<AuthChallenge, TelegramError> {
        self.phone_start(phone)
    }
    fn complete_login(
        &self,
        c: &AuthChallenge,
        code: &str,
        pw: Option<&str>,
    ) -> Result<(SessionToken, AccountInfo), TelegramError> {
        self.phone_complete(c, code, pw)
    }
    fn start_qr_login(&self) -> Result<(QrLoginChallengeId, QrLoginState), TelegramError> {
        self.qr_start()
    }
    fn poll_qr_login(&self, id: &QrLoginChallengeId) -> Result<QrLoginState, TelegramError> {
        self.qr_poll(id)
    }
    fn complete_qr_login_2fa(
        &self,
        id: &QrLoginChallengeId,
        pw: &str,
    ) -> Result<(SessionToken, AccountInfo), TelegramError> {
        self.qr_password(id, pw)
    }
    fn cancel_qr_login(&self, id: &QrLoginChallengeId) {
        if let Ok(mut p) = self.pending_qr.lock() {
            p.remove(id);
        }
    }
    fn bind_account_session(&self, session: &SessionToken, id: &str) -> Result<(), TelegramError> {
        self.bind(session, id)
    }
    fn check_session(&self, session: &SessionToken) -> Result<AccountInfo, TelegramError> {
        self.with_read_session(session, async |client, _| {
            let ok = client
                .is_authorized()
                .await
                .map_err(|e| map_invocation_error("check_session", e))?;
            if !ok {
                return Err(TelegramError::SessionRevoked);
            }
            let me = client
                .get_me()
                .await
                .map_err(|e| map_invocation_error("check_session", e))?;
            Ok(user_to_account_info(&me))
        })
    }

    fn revoke_session(&self, session: &SessionToken) -> Result<(), TelegramError> {
        let result = self.with_session(session, async |client, _| {
            client
                .sign_out()
                .await
                .map_err(|e| map_invocation_error("revoke_session", e))?;
            Ok(())
        });
        self.evict_session(session);
        result
    }

    fn resolve_channel_by_id(
        &self,
        session: &SessionToken,
        channel_id: i64,
    ) -> Result<PeerInfo, TelegramError> {
        self.with_read_session(session, async |client, store| {
            super::grammers_peers::resolve_channel_id_live(&client, &store, channel_id).await
        })
    }

    fn resolve_public_peer(
        &self,
        session: &SessionToken,
        username: &str,
    ) -> Result<PeerInfo, TelegramError> {
        let username = username.to_string();
        self.with_read_session(session, async |client, store| {
            let peer = resolve_public_peer_live(&client, &username).await?;
            store.remember(&peer)?;
            Ok(peer)
        })
    }

    fn check_or_join_invite(
        &self,
        session: &SessionToken,
        invite_hash: &str,
        join: bool,
    ) -> Result<InviteOutcome, TelegramError> {
        let hash = invite_hash.to_string();
        self.with_session(session, async |client, store| {
            let result = check_or_join_invite_live(&client, hash, join).await?;
            if let InviteOutcome::Joined(p) | InviteOutcome::AlreadyMember(p) = &result {
                store.remember(p)?;
            }
            Ok(result)
        })
    }

    fn create_peer(
        &self,
        session: &SessionToken,
        kind: PeerKind,
        title: &str,
        about: &str,
    ) -> Result<(PeerInfo, String), TelegramError> {
        if !kind.is_supported_for_spot() {
            return Err(TelegramError::UnsupportedDirectDialog);
        }
        let title = title.to_string();
        let about = about.to_string();
        self.with_session(session, async |client, store| {
            let result = create_peer_live(&client, kind, title, about).await?;
            store.remember(&result.0)?;
            Ok(result)
        })
    }

    fn get_peer_info(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
    ) -> Result<PeerInfo, TelegramError> {
        let decoded = DecodedLivePeer::parse(peer_id)?;
        self.with_read_session(session, async |client, _| {
            retry_flood_wait_async(async || fetch_live_peer_info(&client, decoded).await).await
        })
    }

    fn edit_peer_about(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        new_about: &str,
    ) -> Result<(), TelegramError> {
        let actual = new_about.chars().count();
        if actual > DEFAULT_ABOUT_LIMIT {
            return Err(TelegramError::AboutTooLong {
                limit: DEFAULT_ABOUT_LIMIT,
                actual,
            });
        }
        let decoded = DecodedLivePeer::parse(peer_id)?;
        let about = new_about.to_string();
        self.with_session(session, async |client, _| {
            retry_flood_wait_async(async || {
                client
                    .invoke(&tl::functions::messages::EditChatAbout {
                        peer: decoded.to_input_peer(),
                        about: about.clone(),
                    })
                    .await
                    .map_err(|e| map_invocation_error("edit_peer_about", e))
            })
            .await?;
            Ok(())
        })
    }

    fn set_channel_username(
        &self,
        s: &SessionToken,
        id: &PeerId,
        name: &str,
    ) -> Result<PeerInfo, TelegramError> {
        if !super::valid_channel_username(name) {
            return Err(TelegramError::Internal("invalid Telegram username".into()));
        }
        let peer = DecodedLivePeer::parse(id)?;
        let DecodedLivePeer::Channel { id, access_hash } = peer else {
            return Err(TelegramError::UnsupportedDirectDialog);
        };
        self.with_session(s, async |client, store| {
            client
                .invoke(&tl::functions::channels::UpdateUsername {
                    channel: tl::enums::InputChannel::Channel(tl::types::InputChannel {
                        channel_id: id,
                        access_hash,
                    }),
                    username: name.into(),
                })
                .await
                .map_err(|e| map_invocation_error("set_channel_username", e))?;
            let p = fetch_live_peer_info(&client, peer).await?;
            store.remember(&p)?;
            Ok(p)
        })
    }
    fn edit_peer_title(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        new_title: &str,
    ) -> Result<(), TelegramError> {
        let decoded = DecodedLivePeer::parse(peer_id)?;
        let title = new_title.to_string();
        self.with_session(session, async |client, _| {
            match decoded {
                DecodedLivePeer::Channel { id, access_hash } => {
                    client
                        .invoke(&tl::functions::channels::EditTitle {
                            channel: tl::enums::InputChannel::Channel(tl::types::InputChannel {
                                channel_id: id,
                                access_hash,
                            }),
                            title,
                        })
                        .await
                        .map_err(|e| map_invocation_error("edit_peer_title", e))?;
                }
                DecodedLivePeer::BasicChat { id } => {
                    client
                        .invoke(&tl::functions::messages::EditChatTitle { chat_id: id, title })
                        .await
                        .map_err(|e| map_invocation_error("edit_peer_title", e))?;
                }
            }
            Ok(())
        })
    }

    fn delete_peer(&self, session: &SessionToken, peer_id: &PeerId) -> Result<(), TelegramError> {
        let decoded = DecodedLivePeer::parse(peer_id)?;
        self.with_session(session, async |client, _| {
            match decoded {
                DecodedLivePeer::Channel { id, access_hash } => {
                    client
                        .invoke(&tl::functions::channels::DeleteChannel {
                            channel: tl::enums::InputChannel::Channel(tl::types::InputChannel {
                                channel_id: id,
                                access_hash,
                            }),
                        })
                        .await
                        .map_err(|e| map_invocation_error("delete_peer", e))?;
                }
                DecodedLivePeer::BasicChat { id } => {
                    client
                        .invoke(&tl::functions::messages::DeleteChat { chat_id: id })
                        .await
                        .map_err(|e| map_invocation_error("delete_peer", e))?;
                }
            }
            Ok(())
        })
    }

    fn send_document(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        filename: &str,
        mime_type: &str,
        bytes: &[u8],
        caption: &str,
    ) -> Result<MessageRef, TelegramError> {
        self.send_document_formatted(session, peer_id, filename, mime_type, bytes, caption, &[])
    }
    #[allow(clippy::too_many_arguments)]
    fn send_document_formatted(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        filename: &str,
        mime_type: &str,
        bytes: &[u8],
        caption: &str,
        entities: &[crate::spot::markdown::TelegramEntity],
    ) -> Result<MessageRef, TelegramError> {
        self.send_document_with_thumb(
            session, peer_id, filename, mime_type, bytes, caption, entities, None,
        )
    }
    #[allow(clippy::too_many_arguments)]
    fn send_document_with_thumb(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        filename: &str,
        mime_type: &str,
        bytes: &[u8],
        caption: &str,
        entities: &[crate::spot::markdown::TelegramEntity],
        thumb: Option<&[u8]>,
    ) -> Result<MessageRef, TelegramError> {
        self.upload_with_thumb(
            session, peer_id, filename, mime_type, bytes, caption, entities, thumb,
        )
    }
    fn edit_message_caption(
        &self,
        s: &SessionToken,
        p: &PeerId,
        id: u64,
        caption: &str,
        entities: &[crate::spot::markdown::TelegramEntity],
    ) -> Result<(), TelegramError> {
        self.replace_caption(s, p, id, caption, entities)
    }
    #[allow(clippy::too_many_arguments)]
    fn edit_message_document(
        &self,
        s: &SessionToken,
        p: &PeerId,
        id: u64,
        n: &str,
        m: &str,
        b: &[u8],
        c: &str,
    ) -> Result<TelegramMessage, TelegramError> {
        self.replace_document(s, p, id, n, m, b, c)
    }
    fn send_text(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        text: &str,
    ) -> Result<MessageRef, TelegramError> {
        let peer_ref = DecodedLivePeer::parse(peer_id)?.to_peer_ref()?;
        let text = text.to_string();
        let peer_id_out = peer_id.clone();
        self.with_session(session, async |client, _| {
            let sent = client
                .send_message(peer_ref, text)
                .await
                .map_err(|e| map_invocation_error("send_text", e))?;
            Ok(MessageRef {
                peer_id: peer_id_out,
                local_msg_id: u64::try_from(sent.id()).unwrap_or(0),
                doc_id: None,
            })
        })
    }

    fn get_history_page(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        before_local_id: Option<u64>,
        limit: usize,
    ) -> Result<HistoryPage, TelegramError> {
        let peer_ref = DecodedLivePeer::parse(peer_id)?.to_peer_ref()?;
        let capped = limit.clamp(1, 100);
        self.with_read_session(session, async |client, _| {
            let mut iter = client.iter_messages(peer_ref).limit(capped + 1);
            if let Some(before) = before_local_id {
                iter = iter.offset_id(i32::try_from(before).unwrap_or(i32::MAX));
            }
            let mut messages = Vec::with_capacity(capped + 1);
            while let Some(msg) = iter
                .next()
                .await
                .map_err(|e| map_invocation_error("get_history_page", e))?
            {
                messages.push(map_message(&msg));
            }
            let has_more = messages.len() > capped;
            messages.truncate(capped);
            Ok(HistoryPage { messages, has_more })
        })
    }

    fn get_message_by_id(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        local_msg_id: u64,
    ) -> Result<Option<TelegramMessage>, TelegramError> {
        let peer_ref = DecodedLivePeer::parse(peer_id)?.to_peer_ref()?;
        let id = i32::try_from(local_msg_id).map_err(|_| TelegramError::NotFound)?;
        self.with_read_session(session, async |client, _| {
            let list = retry_flood_wait_async(async || {
                client
                    .get_messages_by_id(peer_ref, &[id])
                    .await
                    .map_err(|e| map_invocation_error("get_message_by_id", e))
            })
            .await?;
            Ok(list.into_iter().next().flatten().map(|m| map_message(&m)))
        })
    }

    fn download_message_thumbnail(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        local_msg_id: u64,
        max_bytes: usize,
    ) -> Result<Option<Vec<u8>>, TelegramError> {
        self.read_thumbnail(session, peer_id, local_msg_id, max_bytes)
    }
    fn download_document(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        doc_id: &DocumentId,
    ) -> Result<Vec<u8>, TelegramError> {
        self.download_document_limited(session, peer_id, doc_id, usize::MAX)
    }
    fn download_document_limited(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        doc_id: &DocumentId,
        limit: usize,
    ) -> Result<Vec<u8>, TelegramError> {
        let peer_ref = DecodedLivePeer::parse(peer_id)?.to_peer_ref()?;
        let msg_id = doc_id
            .0
            .strip_prefix("msg:")
            .and_then(|s| s.parse::<i32>().ok())
            .ok_or(TelegramError::NotFound)?;
        self.with_read_session(session, async |client, _| {
            let list = retry_flood_wait_async(async || {
                client
                    .get_messages_by_id(peer_ref, &[msg_id])
                    .await
                    .map_err(|e| map_invocation_error("download_document", e))
            })
            .await?;
            let msg = list
                .into_iter()
                .next()
                .flatten()
                .ok_or(TelegramError::NotFound)?;
            let media = msg.media().ok_or(TelegramError::NotFound)?;
            let doc = map_message(&msg).document;
            let mut meter = super::transfer::Meter::new(
                false,
                doc.as_ref().map_or("document", |d| d.filename.as_str()),
                doc.as_ref().map_or(0, |d| d.size_bytes as u64),
            );
            let mut download = client.iter_download(&media);
            let mut chunks = 0i32;
            let mut out = Vec::new();
            while let Some(chunk) = retry_flood_wait_async(async || {
                match download.next().await {
                    Ok(chunk) => Ok(chunk),
                    Err(e) => {
                        // DownloadIter consumes its request on error; restore the next unread chunk.
                        download = client.iter_download(&media).skip_chunks(chunks);
                        Err(map_invocation_error("download_document", e))
                    }
                }
            })
            .await?
            {
                if chunk.len() > limit.saturating_sub(out.len()) {
                    return Err(TelegramError::Internal(
                        "document exceeds size limit".into(),
                    ));
                }
                chunks = chunks
                    .checked_add(1)
                    .ok_or_else(|| TelegramError::Internal("too many download chunks".into()))?;
                out.extend_from_slice(&chunk);
                meter.advance(out.len() as u64, false);
            }
            meter.advance(out.len() as u64, true);
            Ok(out)
        })
    }

    fn delete_messages(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        local_msg_ids: &[u64],
    ) -> Result<DeleteOutcome, TelegramError> {
        let peer_ref = DecodedLivePeer::parse(peer_id)?.to_peer_ref()?;
        let ids: Vec<i32> = local_msg_ids
            .iter()
            .filter_map(|id| i32::try_from(*id).ok())
            .collect();
        self.with_session(session, async |client, _| {
            let count = client
                .delete_messages(peer_ref, &ids)
                .await
                .map_err(|e| map_invocation_error("delete_messages", e))?;
            if count >= local_msg_ids.len() {
                Ok(DeleteOutcome {
                    deleted: local_msg_ids.to_vec(),
                    refused: Vec::new(),
                })
            } else {
                let after = client
                    .get_messages_by_id(peer_ref, &ids)
                    .await
                    .map_err(|e| map_invocation_error("delete_messages", e))?;
                let mut deleted = Vec::new();
                let mut refused = Vec::new();
                for (orig, maybe_msg) in local_msg_ids.iter().copied().zip(after) {
                    if maybe_msg.is_none() {
                        deleted.push(orig);
                    } else {
                        refused.push(orig);
                    }
                }
                Ok(DeleteOutcome { deleted, refused })
            }
        })
    }
}

#[path = "grammers_media.rs"]
mod media;

#[path = "grammers_thumbnail.rs"]
mod thumbnail;
