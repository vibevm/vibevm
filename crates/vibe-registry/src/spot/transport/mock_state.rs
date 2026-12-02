//! Serializable stateful server model and auth/setup methods for the mock Telegram server.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-MOCK-FIRST");

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use super::{
    AccountInfo, AuthChallenge, DEFAULT_ABOUT_LIMIT, DocumentId, DocumentMeta, LoginChallengeId,
    PeerId, PeerInfo, PeerKind, SessionToken, TelegramError,
};

/// Per-account × per-peer operation rights modeled explicitly on the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerRights {
    pub read_history: bool,
    pub send_document: bool,
    pub send_text: bool,
    pub edit_about: bool,
    pub edit_title: bool,
    pub delete_own_message: bool,
    pub delete_any_message: bool,
    pub delete_peer: bool,
}

impl PeerRights {
    pub fn full_admin() -> Self {
        Self {
            read_history: true,
            send_document: true,
            send_text: true,
            edit_about: true,
            edit_title: true,
            delete_own_message: true,
            delete_any_message: true,
            delete_peer: true,
        }
    }

    pub fn reader_only() -> Self {
        Self {
            read_history: true,
            send_document: false,
            send_text: false,
            edit_about: false,
            edit_title: false,
            delete_own_message: false,
            delete_any_message: false,
            delete_peer: false,
        }
    }
}

/// Lifecycle state of a private invite hash on the mock server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InviteState {
    Active,
    RequiresApproval,
    Expired,
    Revoked,
}

/// Deterministic fault injected on matching server operations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FaultKind {
    EditRefused,
    FloodWait(u32),
    /// Server applies the remote mutation first, then returns `TimeoutAfterWrite`.
    TimeoutAfterWrite,
    Disconnected,
    /// Refuse deleting specific local message IDs while allowing others.
    PartialDeleteRefusal(Vec<u64>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaultRule {
    pub user_id: Option<String>,
    pub op: String,
    pub kind: FaultKind,
}

/// Secret-free call record captured by the mock server for test assertions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordedCall {
    pub op: String,
    pub user_id: Option<String>,
    pub peer_id: Option<PeerId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct MockUser {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,

    pub user_id: String,
    pub phone: String,
    pub display_name: String,
    pub expected_code: String,
    pub password_2fa: Option<String>,
    pub next_local_msg_id: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct MockChallenge {
    pub user_id: String,
    pub requires_2fa: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct MockSession {
    pub user_id: String,
    pub revoked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct MockInvite {
    pub peer_id: PeerId,
    pub state: InviteState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct MockLogicalMessage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail_bytes_len: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entities: Vec<crate::spot::markdown::TelegramEntity>,
    pub seq: u64,
    pub author_user_id: String,
    pub date_unix: i64,
    pub text: String,
    pub document: Option<DocumentMeta>,
    /// For channels/supergroups: single shared channel msg id.
    pub shared_msg_id: Option<u64>,
    /// For `BasicGroup`: distinct per-account local message IDs!
    pub per_account_msg_ids: BTreeMap<String, u64>,
    pub deleted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct MockPeer {
    pub id: PeerId,
    pub kind: PeerKind,
    pub title: String,
    pub about: String,
    pub username: Option<String>,
    pub about_limit: usize,
    pub prior_history_visible: bool,
    pub deleted: bool,
    pub next_shared_msg_id: u64,
    /// `user_id -> visible_from_seq` (0 if full history visible).
    pub members: BTreeMap<String, u64>,
    pub pending_approvals: BTreeSet<String>,
    pub rights: BTreeMap<String, PeerRights>,
    pub messages: Vec<MockLogicalMessage>,
}

impl MockPeer {
    pub fn to_info(&self) -> PeerInfo {
        PeerInfo {
            id: self.id.clone(),
            kind: self.kind,
            title: self.title.clone(),
            about: self.about.clone(),
            username: self.username.clone(),
            about_limit: self.about_limit,
        }
    }

    pub fn local_id_for(&self, msg: &MockLogicalMessage, user_id: &str) -> Option<u64> {
        if self.kind.uses_per_account_message_ids() {
            msg.per_account_msg_ids.get(user_id).copied()
        } else {
            msg.shared_msg_id
        }
    }
}

/// Complete serializable state of the mock Telegram server.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct MockState {
    #[serde(default)]
    pub(crate) qr_script: Option<super::mock_qr::Script>,
    #[serde(default)]
    pub(crate) qr_pending: BTreeMap<String, super::mock_qr::Script>,
    #[serde(default)]
    pub late_phone_2fa: bool,
    pub(crate) next_seq: u64,
    pub(crate) clock_unix: i64,
    pub(crate) users: BTreeMap<String, MockUser>,
    pub(crate) challenges: BTreeMap<String, MockChallenge>,
    pub(crate) sessions: BTreeMap<String, MockSession>,
    pub(crate) peers: BTreeMap<PeerId, MockPeer>,
    pub(crate) invites: BTreeMap<String, MockInvite>,
    /// Lossless raw document bytes stored as standard base64 for JSON persistence.
    pub(crate) documents_b64: BTreeMap<DocumentId, String>,
    pub(crate) faults: VecDeque<FaultRule>,
    pub(crate) calls: Vec<RecordedCall>,
}

impl MockState {
    pub fn new() -> Self {
        Self {
            next_seq: 1,
            clock_unix: 1_795_900_000,
            ..Self::default()
        }
    }

    pub(crate) fn alloc_seq(&mut self) -> u64 {
        let s = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        s
    }

    pub fn set_account_username(
        &mut self,
        id: &str,
        username: Option<String>,
    ) -> Result<(), TelegramError> {
        self.users
            .get_mut(id)
            .ok_or(TelegramError::NotFound)?
            .username = username;
        Ok(())
    }
    pub fn add_user(
        &mut self,
        user_id: impl Into<String>,
        phone: impl Into<String>,
        display_name: impl Into<String>,
        expected_code: impl Into<String>,
        password_2fa: Option<String>,
    ) {
        let user_id = user_id.into();
        let ordinal = (self.users.len() as u64) + 1;
        self.users.insert(
            user_id.clone(),
            MockUser {
                username: None,
                user_id,
                phone: phone.into(),
                display_name: display_name.into(),
                expected_code: expected_code.into(),
                password_2fa,
                next_local_msg_id: ordinal * 1000 + 1,
            },
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn seed_peer(
        &mut self,
        id: PeerId,
        kind: PeerKind,
        title: impl Into<String>,
        about: impl Into<String>,
        username: Option<String>,
        creator_user_id: &str,
        prior_history_visible: bool,
    ) -> String {
        let mut members = BTreeMap::new();
        let mut rights = BTreeMap::new();
        members.insert(creator_user_id.to_owned(), 0);
        rights.insert(creator_user_id.to_owned(), PeerRights::full_admin());
        let peer = MockPeer {
            id: id.clone(),
            kind,
            title: title.into(),
            about: about.into(),
            username: username.map(|u| u.to_ascii_lowercase()),
            about_limit: DEFAULT_ABOUT_LIMIT,
            prior_history_visible,
            deleted: false,
            next_shared_msg_id: 1,
            members,
            pending_approvals: BTreeSet::new(),
            rights,
            messages: Vec::new(),
        };
        self.peers.insert(id.clone(), peer);
        let seq = self.alloc_seq();
        let invite_hash = format!("syn_inv_{seq}");
        self.invites.insert(
            invite_hash.clone(),
            MockInvite {
                peer_id: id,
                state: InviteState::Active,
            },
        );
        invite_hash
    }

    pub fn set_invite_state(&mut self, invite_hash: &str, state: InviteState) {
        if let Some(inv) = self.invites.get_mut(invite_hash) {
            inv.state = state;
        }
    }

    pub fn approve_join_request(&mut self, peer_id: &PeerId, user_id: &str, rights: PeerRights) {
        let visible_from = self
            .peers
            .get(peer_id)
            .map(|p| {
                if p.prior_history_visible {
                    0
                } else {
                    self.next_seq
                }
            })
            .unwrap_or(0);
        if let Some(peer) = self.peers.get_mut(peer_id) {
            peer.pending_approvals.remove(user_id);
            peer.members.insert(user_id.to_owned(), visible_from);
            peer.rights.insert(user_id.to_owned(), rights);
            self.assign_existing_basic_group_ids(peer_id, user_id, visible_from);
        }
    }

    pub fn add_member_with_rights(&mut self, peer_id: &PeerId, user_id: &str, rights: PeerRights) {
        let visible_from = self
            .peers
            .get(peer_id)
            .map(|p| {
                if p.prior_history_visible {
                    0
                } else {
                    self.next_seq
                }
            })
            .unwrap_or(0);
        if let Some(peer) = self.peers.get_mut(peer_id) {
            peer.members.insert(user_id.to_owned(), visible_from);
            peer.rights.insert(user_id.to_owned(), rights);
        }
        self.assign_existing_basic_group_ids(peer_id, user_id, visible_from);
    }

    pub fn set_rights(&mut self, peer_id: &PeerId, user_id: &str, rights: PeerRights) {
        if let Some(peer) = self.peers.get_mut(peer_id) {
            peer.rights.insert(user_id.to_owned(), rights);
        }
    }

    pub fn push_fault(&mut self, rule: FaultRule) {
        self.faults.push_back(rule);
    }

    pub fn recorded_calls(&self) -> &[RecordedCall] {
        &self.calls
    }

    pub fn clear_calls(&mut self) {
        self.calls.clear();
    }

    fn assign_existing_basic_group_ids(
        &mut self,
        peer_id: &PeerId,
        user_id: &str,
        visible_from: u64,
    ) {
        let is_basic = self
            .peers
            .get(peer_id)
            .is_some_and(|p| p.kind.uses_per_account_message_ids());
        if !is_basic {
            return;
        }
        let mut next_id = self
            .users
            .get(user_id)
            .map_or(9000, |u| u.next_local_msg_id);
        if let Some(peer) = self.peers.get_mut(peer_id) {
            for msg in &mut peer.messages {
                if msg.seq >= visible_from && !msg.per_account_msg_ids.contains_key(user_id) {
                    msg.per_account_msg_ids.insert(user_id.to_owned(), next_id);
                    next_id += 1;
                }
            }
        }
        if let Some(user) = self.users.get_mut(user_id) {
            user.next_local_msg_id = next_id;
        }
    }

    pub(crate) fn record(&mut self, op: &str, user_id: Option<&str>, peer_id: Option<&PeerId>) {
        self.calls.push(RecordedCall {
            op: op.to_owned(),
            user_id: user_id.map(str::to_owned),
            peer_id: peer_id.cloned(),
        });
    }

    fn take_fault(&mut self, op: &str, user_id: Option<&str>) -> Option<FaultKind> {
        let pos = self
            .faults
            .iter()
            .position(|r| r.op == op && (r.user_id.is_none() || r.user_id.as_deref() == user_id))?;
        self.faults.remove(pos).map(|r| r.kind)
    }

    pub(crate) fn check_pre_fault(
        &mut self,
        op: &str,
        user_id: Option<&str>,
    ) -> Result<Option<FaultKind>, TelegramError> {
        match self.take_fault(op, user_id) {
            Some(FaultKind::FloodWait(secs)) => Err(TelegramError::FloodWait { seconds: secs }),
            Some(FaultKind::EditRefused) => Err(TelegramError::PermissionDenied {
                op: "edit_message_document",
            }),
            Some(FaultKind::Disconnected) => Err(TelegramError::Disconnected),
            other => Ok(other),
        }
    }

    pub(crate) fn auth_user(&self, session: &SessionToken) -> Result<AccountInfo, TelegramError> {
        let s = self
            .sessions
            .get(&session.0)
            .ok_or(TelegramError::SessionRevoked)?;
        if s.revoked {
            return Err(TelegramError::SessionRevoked);
        }
        let u = self
            .users
            .get(&s.user_id)
            .ok_or(TelegramError::SessionRevoked)?;
        Ok(AccountInfo {
            user_id: u.user_id.clone(),
            username: u.username.clone(),
            display_name: u.display_name.clone(),
        })
    }

    pub(crate) fn op_start_login(&mut self, phone: &str) -> Result<AuthChallenge, TelegramError> {
        self.record("start_login", None, None);
        self.check_pre_fault("start_login", None)?;
        let user = self
            .users
            .values()
            .find(|u| u.phone == phone)
            .ok_or(TelegramError::NotFound)?
            .clone();
        let seq = self.alloc_seq();
        let cid = format!("chal_{seq}");
        let requires_2fa = user.password_2fa.is_some();
        self.challenges.insert(
            cid.clone(),
            MockChallenge {
                user_id: user.user_id,
                requires_2fa,
            },
        );
        Ok(AuthChallenge {
            delivery_hint: Some("Telegram app".into()),
            challenge_id: LoginChallengeId(cid),
            requires_2fa: requires_2fa && !self.late_phone_2fa,
        })
    }

    pub(crate) fn op_complete_login(
        &mut self,
        challenge: &AuthChallenge,
        code: &str,
        password_2fa: Option<&str>,
    ) -> Result<(SessionToken, AccountInfo), TelegramError> {
        self.record("complete_login", None, None);
        self.check_pre_fault("complete_login", None)?;
        let chal = self
            .challenges
            .get(&challenge.challenge_id.0)
            .ok_or(TelegramError::InvalidCode)?
            .clone();
        let user = self
            .users
            .get(&chal.user_id)
            .ok_or(TelegramError::NotFound)?
            .clone();
        if user.expected_code != code {
            return Err(TelegramError::InvalidCode);
        }
        if let Some(expected_pw) = &user.password_2fa {
            match password_2fa {
                None => return Err(TelegramError::Password2faRequired),
                Some(pw) if pw != expected_pw => return Err(TelegramError::InvalidPassword),
                Some(_) => {}
            }
        }
        self.challenges.remove(&challenge.challenge_id.0);
        let seq = self.alloc_seq();
        let tok = format!("sess_{}_{seq}", user.user_id);
        self.sessions.insert(
            tok.clone(),
            MockSession {
                user_id: user.user_id.clone(),
                revoked: false,
            },
        );
        Ok((
            SessionToken(tok),
            AccountInfo {
                user_id: user.user_id,
                username: user.username,
                display_name: user.display_name,
            },
        ))
    }

    pub(crate) fn op_check_session(
        &mut self,
        session: &SessionToken,
    ) -> Result<AccountInfo, TelegramError> {
        let info = self.auth_user(session);
        let uid = info.as_ref().ok().map(|i| i.user_id.as_str());
        self.record("check_session", uid, None);
        self.check_pre_fault("check_session", uid)?;
        info
    }

    pub(crate) fn op_revoke_session(
        &mut self,
        session: &SessionToken,
    ) -> Result<(), TelegramError> {
        let user = self.auth_user(session)?;
        self.record("revoke_session", Some(&user.user_id), None);
        self.check_pre_fault("revoke_session", Some(&user.user_id))?;
        if let Some(s) = self.sessions.get_mut(&session.0) {
            s.revoked = true;
        }
        Ok(())
    }
}

impl MockState {
    pub(super) fn set_username(
        &mut self,
        s: &SessionToken,
        id: &PeerId,
        name: &str,
    ) -> Result<PeerInfo, TelegramError> {
        let user = self.auth_user(s)?;
        if !super::valid_channel_username(name)
            || self.peers.iter().any(|(k, p)| {
                k != id
                    && !p.deleted
                    && p.username
                        .as_ref()
                        .is_some_and(|u| u.eq_ignore_ascii_case(name))
            })
        {
            return Err(TelegramError::Internal(
                "username invalid or unavailable".into(),
            ));
        }
        self.record("set_channel_username", Some(&user.user_id), Some(id));
        let p = self
            .peers
            .get_mut(id)
            .filter(|p| !p.deleted)
            .ok_or(TelegramError::NotFound)?;
        if !matches!(
            p.kind,
            PeerKind::PublicChannel | PeerKind::PrivateChannel | PeerKind::Supergroup
        ) || !p.rights.get(&user.user_id).is_some_and(|r| r.edit_title)
        {
            return Err(TelegramError::PermissionDenied {
                op: "set_channel_username",
            });
        }
        p.username = Some(name.to_ascii_lowercase());
        if p.kind == PeerKind::PrivateChannel {
            p.kind = PeerKind::PublicChannel;
        }
        Ok(p.to_info())
    }
}
