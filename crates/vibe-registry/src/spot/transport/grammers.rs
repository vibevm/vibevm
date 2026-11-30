//! Live Telegram MTProto user-client adapter implementing `TelegramTransport`
//! over `grammers-client` 0.12 (`PROP-078#SPOT-TRANSPORT`, `PROP-080#TG-ACCOUNT`).
//!
//! Contains ZERO Spot wire/protocol/catalog/redirect/recovery logic — only the
//! narrow Telegram primitives shared with `MockTelegramServer`.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Arc, Mutex};

use grammers_client::Client;
use grammers_client::client::{LoginToken, PasswordToken, SignInError};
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

struct PendingLogin {
    store: Arc<GrammersSessionStore>,
    client: Client,
    runner: JoinHandle<()>,
    login_token: LoginToken,
    password_token: Option<PasswordToken>,
}

/// Live MTProto user-client adapter backed by `grammers-client`.
pub struct GrammersTransport {
    api: GrammersApiConfig,
    runtime: Runtime,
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
            pending_logins: Mutex::new(HashMap::new()),
        })
    }

    fn with_session<T, F>(&self, session: &SessionToken, f: F) -> Result<T, TelegramError>
    where
        F: AsyncFnOnce(Client, Arc<GrammersSessionStore>) -> Result<T, TelegramError>,
    {
        let store = Arc::new(GrammersSessionStore::from_token(session)?);
        let api_id = self.api.api_id;
        self.runtime.block_on(async move {
            let pool = SenderPool::new(Arc::clone(&store), api_id);
            let client = Client::new(pool.handle);
            let runner = tokio::spawn(async move {
                let _ = pool.runner.run().await;
            });
            let result = f(client, store).await;
            runner.abort();
            result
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
        let store = Arc::new(GrammersSessionStore::default());
        let api_id = self.api.api_id;
        let api_hash = self.api.api_hash.clone();
        let phone = phone.to_string();
        let challenge_id = random_challenge_id()?;

        let pending = self.runtime.block_on(async move {
            let pool = SenderPool::new(Arc::clone(&store), api_id);
            let client = Client::new(pool.handle);
            let runner = tokio::spawn(async move {
                let _ = pool.runner.run().await;
            });
            let login_token = match client.request_login_code(&phone, &api_hash).await {
                Ok(tok) => tok,
                Err(err) => {
                    runner.abort();
                    return Err(map_invocation_error("start_login", err));
                }
            };
            Ok(PendingLogin {
                store,
                client,
                runner,
                login_token,
                password_token: None,
            })
        })?;

        self.pending_logins
            .lock()
            .map_err(|_| TelegramError::Internal("login state lock poisoned".into()))?
            .insert(challenge_id.clone(), pending);

        Ok(AuthChallenge {
            challenge_id,
            requires_2fa: false,
        })
    }

    fn complete_login(
        &self,
        challenge: &AuthChallenge,
        code: &str,
        password_2fa: Option<&str>,
    ) -> Result<(SessionToken, AccountInfo), TelegramError> {
        let mut pending = self
            .pending_logins
            .lock()
            .map_err(|_| TelegramError::Internal("login state lock poisoned".into()))?
            .remove(&challenge.challenge_id)
            .ok_or(TelegramError::InvalidCode)?;

        let code = code.to_string();
        let pw = password_2fa.map(str::to_string);
        let outcome = self.runtime.block_on(async {
            if let Some(pw_tok) = pending.password_token.take() {
                let Some(password) = pw else {
                    pending.password_token = Some(pw_tok);
                    return Err((Some(pending), TelegramError::Password2faRequired));
                };
                match pending.client.check_password(pw_tok, password).await {
                    Ok(user) => Ok((pending, user)),
                    Err(SignInError::InvalidPassword(next_tok)) => {
                        pending.password_token = Some(next_tok);
                        Err((Some(pending), TelegramError::InvalidPassword))
                    }
                    Err(SignInError::Other(e)) => {
                        Err((None, map_invocation_error("complete_login", e)))
                    }
                    Err(_) => Err((None, TelegramError::InvalidPassword)),
                }
            } else {
                match pending.client.sign_in(&pending.login_token, &code).await {
                    Ok(user) => Ok((pending, user)),
                    Err(SignInError::PasswordRequired(pw_tok)) => {
                        if let Some(password) = pw {
                            match pending.client.check_password(pw_tok, password).await {
                                Ok(user) => Ok((pending, user)),
                                Err(SignInError::InvalidPassword(next_tok)) => {
                                    pending.password_token = Some(next_tok);
                                    Err((Some(pending), TelegramError::InvalidPassword))
                                }
                                Err(SignInError::Other(e)) => {
                                    Err((None, map_invocation_error("complete_login", e)))
                                }
                                Err(_) => Err((None, TelegramError::InvalidPassword)),
                            }
                        } else {
                            pending.password_token = Some(pw_tok);
                            Err((Some(pending), TelegramError::Password2faRequired))
                        }
                    }
                    Err(SignInError::InvalidCode) => Err((None, TelegramError::InvalidCode)),
                    Err(SignInError::Other(e)) => {
                        Err((None, map_invocation_error("complete_login", e)))
                    }
                    Err(other) => Err((None, TelegramError::Internal(other.to_string()))),
                }
            }
        });

        match outcome {
            Ok((done, user)) => {
                let info = user_to_account_info(&user);
                let token = done.store.to_token()?;
                done.runner.abort();
                Ok((token, info))
            }
            Err((Some(keep), err)) => {
                self.pending_logins
                    .lock()
                    .map_err(|_| TelegramError::Internal("login state lock poisoned".into()))?
                    .insert(challenge.challenge_id.clone(), keep);
                Err(err)
            }
            Err((None, err)) => Err(err),
        }
    }

    fn check_session(&self, session: &SessionToken) -> Result<AccountInfo, TelegramError> {
        self.with_session(session, async |client, _| {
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
        self.with_session(session, async |client, _| {
            client
                .sign_out()
                .await
                .map_err(|e| map_invocation_error("revoke_session", e))?;
            Ok(())
        })
    }

    fn resolve_channel_by_id(
        &self,
        session: &SessionToken,
        channel_id: i64,
    ) -> Result<PeerInfo, TelegramError> {
        self.with_session(session, async |client, store| {
            super::grammers_peers::resolve_channel_id_live(&client, &store, channel_id).await
        })
    }

    fn resolve_public_peer(
        &self,
        session: &SessionToken,
        username: &str,
    ) -> Result<PeerInfo, TelegramError> {
        let username = username.to_string();
        self.with_session(session, async |client, _| {
            resolve_public_peer_live(&client, &username).await
        })
    }

    fn check_or_join_invite(
        &self,
        session: &SessionToken,
        invite_hash: &str,
        join: bool,
    ) -> Result<InviteOutcome, TelegramError> {
        let hash = invite_hash.to_string();
        self.with_session(session, async |client, _| {
            check_or_join_invite_live(&client, hash, join).await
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
        self.with_session(session, async |client, _| {
            create_peer_live(&client, kind, title, about).await
        })
    }

    fn get_peer_info(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
    ) -> Result<PeerInfo, TelegramError> {
        let decoded = DecodedLivePeer::parse(peer_id)?;
        self.with_session(session, async |client, _| {
            fetch_live_peer_info(&client, decoded).await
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
            client
                .invoke(&tl::functions::messages::EditChatAbout {
                    peer: decoded.to_input_peer(),
                    about,
                })
                .await
                .map_err(|e| map_invocation_error("edit_peer_about", e))?;
            Ok(())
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
        _mime_type: &str,
        bytes: &[u8],
        caption: &str,
    ) -> Result<MessageRef, TelegramError> {
        let peer_ref = DecodedLivePeer::parse(peer_id)?.to_peer_ref()?;
        let filename = filename.to_string();
        let data = bytes.to_vec();
        let caption = caption.to_string();
        let peer_id_out = peer_id.clone();

        self.with_session(session, async |client, _| {
            let mut cursor = Cursor::new(data.clone());
            let uploaded = client
                .upload_stream(&mut cursor, data.len(), filename)
                .await
                .map_err(|e| TelegramError::Internal(format!("uploading document: {e}")))?;
            // ALWAYS send as an original document (NEVER as a recompressed photo)!
            let input = InputMessage::new().text(caption).document(uploaded);
            let sent = client
                .send_message(peer_ref, input)
                .await
                .map_err(|e| map_invocation_error("send_document", e))?;
            let local_msg_id = u64::try_from(sent.id()).unwrap_or(0);
            Ok(MessageRef {
                peer_id: peer_id_out,
                local_msg_id,
                doc_id: Some(DocumentId(format!("msg:{local_msg_id}"))),
            })
        })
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
        self.with_session(session, async |client, _| {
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
        self.with_session(session, async |client, _| {
            let list = client
                .get_messages_by_id(peer_ref, &[id])
                .await
                .map_err(|e| map_invocation_error("get_message_by_id", e))?;
            Ok(list.into_iter().next().flatten().map(|m| map_message(&m)))
        })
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
        self.with_session(session, async |client, _| {
            let list = client
                .get_messages_by_id(peer_ref, &[msg_id])
                .await
                .map_err(|e| map_invocation_error("download_document", e))?;
            let msg = list
                .into_iter()
                .next()
                .flatten()
                .ok_or(TelegramError::NotFound)?;
            let media = msg.media().ok_or(TelegramError::NotFound)?;
            let mut download = client.iter_download(&media);
            let mut out = Vec::new();
            while let Some(chunk) = download
                .next()
                .await
                .map_err(|e| map_invocation_error("download_document", e))?
            {
                if chunk.len() > limit.saturating_sub(out.len()) {
                    return Err(TelegramError::Internal(
                        "document exceeds size limit".into(),
                    ));
                }
                out.extend_from_slice(&chunk);
            }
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
