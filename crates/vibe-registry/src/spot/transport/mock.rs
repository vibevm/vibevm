//! Thread-safe in-memory stateful mock Telegram server (`PROP-086#SPOT-TRANSPORT`).
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-TRANSPORT");

use std::sync::{Arc, Mutex, MutexGuard};

use super::{
    AccountInfo, AuthChallenge, DeleteOutcome, DocumentId, FaultRule, HistoryPage, InviteOutcome,
    InviteState, MessageRef, MockState, PeerId, PeerInfo, PeerKind, PeerRights, RecordedCall,
    SessionToken, TelegramError, TelegramMessage, TelegramTransport,
};

/// In-memory stateful mock Telegram server shared across independent client sessions.
#[derive(Clone, Default)]
pub struct MockTelegramServer {
    state: Arc<Mutex<MockState>>,
}

impl MockTelegramServer {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(MockState::new())),
        }
    }

    pub fn from_state(state: MockState) -> Self {
        Self {
            state: Arc::new(Mutex::new(state)),
        }
    }

    fn lock(&self) -> Result<MutexGuard<'_, MockState>, TelegramError> {
        self.state
            .lock()
            .map_err(|_| TelegramError::Internal("mock server lock poisoned".into()))
    }

    pub fn with_state<T>(&self, f: impl FnOnce(&mut MockState) -> T) -> Result<T, TelegramError> {
        let mut guard = self.lock()?;
        Ok(f(&mut guard))
    }

    pub fn add_user(
        &self,
        user_id: impl Into<String>,
        phone: impl Into<String>,
        display_name: impl Into<String>,
        expected_code: impl Into<String>,
        password_2fa: Option<String>,
    ) -> Result<(), TelegramError> {
        self.with_state(|s| s.add_user(user_id, phone, display_name, expected_code, password_2fa))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn seed_peer(
        &self,
        id: PeerId,
        kind: PeerKind,
        title: impl Into<String>,
        about: impl Into<String>,
        username: Option<String>,
        creator_user_id: &str,
        prior_history_visible: bool,
    ) -> Result<String, TelegramError> {
        self.with_state(|s| {
            s.seed_peer(
                id,
                kind,
                title,
                about,
                username,
                creator_user_id,
                prior_history_visible,
            )
        })
    }

    pub fn set_invite_state(
        &self,
        invite_hash: &str,
        state: InviteState,
    ) -> Result<(), TelegramError> {
        self.with_state(|s| s.set_invite_state(invite_hash, state))
    }

    pub fn approve_join_request(
        &self,
        peer_id: &PeerId,
        user_id: &str,
        rights: PeerRights,
    ) -> Result<(), TelegramError> {
        self.with_state(|s| s.approve_join_request(peer_id, user_id, rights))
    }

    pub fn add_member_with_rights(
        &self,
        peer_id: &PeerId,
        user_id: &str,
        rights: PeerRights,
    ) -> Result<(), TelegramError> {
        self.with_state(|s| s.add_member_with_rights(peer_id, user_id, rights))
    }

    pub fn set_rights(
        &self,
        peer_id: &PeerId,
        user_id: &str,
        rights: PeerRights,
    ) -> Result<(), TelegramError> {
        self.with_state(|s| s.set_rights(peer_id, user_id, rights))
    }

    pub fn push_fault(&self, rule: FaultRule) -> Result<(), TelegramError> {
        self.with_state(|s| s.push_fault(rule))
    }

    pub fn recorded_calls(&self) -> Result<Vec<RecordedCall>, TelegramError> {
        self.with_state(|s| s.recorded_calls().to_vec())
    }

    pub fn clear_calls(&self) -> Result<(), TelegramError> {
        self.with_state(|s| s.clear_calls())
    }
}

impl TelegramTransport for MockTelegramServer {
    fn account_keyring(
        &self,
        settings: &std::path::Path,
    ) -> Option<std::sync::Arc<dyn crate::spot::accounts::OsKeyringStore>> {
        Some(std::sync::Arc::new(
            crate::spot::accounts::FileMockOsKeyring::new(settings.join("test-keyring.json")),
        ))
    }
    fn start_qr_login(
        &self,
    ) -> Result<(super::QrLoginChallengeId, super::QrLoginState), TelegramError> {
        self.with_state(|s| s.qr_start())?
    }
    fn poll_qr_login(
        &self,
        id: &super::QrLoginChallengeId,
    ) -> Result<super::QrLoginState, TelegramError> {
        self.with_state(|s| s.qr_poll(id))?
    }
    fn complete_qr_login_2fa(
        &self,
        id: &super::QrLoginChallengeId,
        pw: &str,
    ) -> Result<(SessionToken, AccountInfo), TelegramError> {
        self.with_state(|s| s.qr_password(id, pw))?
    }
    fn cancel_qr_login(&self, id: &super::QrLoginChallengeId) {
        let _ = self.with_state(|s| s.qr_cancel(id));
    }
    fn start_login(&self, phone: &str) -> Result<AuthChallenge, TelegramError> {
        self.lock()?.op_start_login(phone)
    }

    fn complete_login(
        &self,
        challenge: &AuthChallenge,
        code: &str,
        password_2fa: Option<&str>,
    ) -> Result<(SessionToken, AccountInfo), TelegramError> {
        self.lock()?
            .op_complete_login(challenge, code, password_2fa)
    }

    fn check_session(&self, session: &SessionToken) -> Result<AccountInfo, TelegramError> {
        self.lock()?.op_check_session(session)
    }

    fn revoke_session(&self, session: &SessionToken) -> Result<(), TelegramError> {
        self.lock()?.op_revoke_session(session)
    }

    fn resolve_channel_by_id(
        &self,
        session: &SessionToken,
        channel_id: i64,
    ) -> Result<PeerInfo, TelegramError> {
        self.lock()?.op_resolve_channel_by_id(session, channel_id)
    }

    fn resolve_public_peer(
        &self,
        session: &SessionToken,
        username: &str,
    ) -> Result<PeerInfo, TelegramError> {
        self.lock()?.op_resolve_public_peer(session, username)
    }

    fn check_or_join_invite(
        &self,
        session: &SessionToken,
        invite_hash: &str,
        join: bool,
    ) -> Result<InviteOutcome, TelegramError> {
        self.lock()?
            .op_check_or_join_invite(session, invite_hash, join)
    }

    fn create_peer(
        &self,
        session: &SessionToken,
        kind: PeerKind,
        title: &str,
        about: &str,
    ) -> Result<(PeerInfo, String), TelegramError> {
        self.lock()?.op_create_peer(session, kind, title, about)
    }

    fn get_peer_info(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
    ) -> Result<PeerInfo, TelegramError> {
        self.lock()?.op_get_peer_info(session, peer_id)
    }

    fn edit_peer_about(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        new_about: &str,
    ) -> Result<(), TelegramError> {
        super::flood::retry_flood_wait(
            || self.lock()?.op_edit_peer_about(session, peer_id, new_about),
            std::thread::sleep,
        )
    }

    fn set_channel_username(
        &self,
        s: &SessionToken,
        id: &PeerId,
        name: &str,
    ) -> Result<PeerInfo, TelegramError> {
        self.lock()?.set_username(s, id, name)
    }
    fn edit_peer_title(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        new_title: &str,
    ) -> Result<(), TelegramError> {
        self.lock()?.op_edit_peer_title(session, peer_id, new_title)
    }

    fn delete_peer(&self, session: &SessionToken, peer_id: &PeerId) -> Result<(), TelegramError> {
        self.lock()?.op_delete_peer(session, peer_id)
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
        self.lock()?.op_send_message(
            session,
            peer_id,
            caption,
            Some((filename, mime_type, bytes)),
            entities,
            thumb,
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
        self.lock()?.edit_caption(s, p, id, caption, entities)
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
        self.lock()?.edit_doc(s, p, id, n, m, b, c)
    }
    fn send_text(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        text: &str,
    ) -> Result<MessageRef, TelegramError> {
        self.lock()?
            .op_send_message(session, peer_id, text, None, &[], None)
    }

    fn get_history_page(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        before_local_id: Option<u64>,
        limit: usize,
    ) -> Result<HistoryPage, TelegramError> {
        self.lock()?
            .op_get_history_page(session, peer_id, before_local_id, limit)
    }

    fn get_message_by_id(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        local_msg_id: u64,
    ) -> Result<Option<TelegramMessage>, TelegramError> {
        self.lock()?
            .op_get_message_by_id(session, peer_id, local_msg_id)
    }

    fn download_message_thumbnail(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        local_msg_id: u64,
        max_bytes: usize,
    ) -> Result<Option<Vec<u8>>, TelegramError> {
        self.lock()?
            .op_thumbnail(session, peer_id, local_msg_id, max_bytes)
    }
    fn download_document(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        doc_id: &DocumentId,
    ) -> Result<Vec<u8>, TelegramError> {
        self.lock()?.op_download_document(session, peer_id, doc_id)
    }

    fn delete_messages(
        &self,
        session: &SessionToken,
        peer_id: &PeerId,
        local_msg_ids: &[u64],
    ) -> Result<DeleteOutcome, TelegramError> {
        self.lock()?
            .op_delete_messages(session, peer_id, local_msg_ids)
    }
}
