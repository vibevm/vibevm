//! Peer, invite, message, document, and deletion operations on `MockState`.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use base64::{Engine as _, engine::general_purpose::STANDARD};

use super::mock_state::MockLogicalMessage;
use super::{
    DEFAULT_ABOUT_LIMIT, DeleteOutcome, DocumentId, DocumentMeta, FaultKind, HistoryPage,
    InviteOutcome, InviteState, MessageRef, MockState, PeerId, PeerInfo, PeerKind, PeerRights,
    SessionToken, TelegramError, TelegramMessage,
};

impl MockState {
    pub(crate) fn op_resolve_channel_by_id(
        &mut self,
        session: &SessionToken,
        channel_id: i64,
    ) -> Result<PeerInfo, TelegramError> {
        let user = self.auth_user(session)?;
        self.record("resolve_channel_by_id", Some(&user.user_id), None);
        self.check_pre_fault("resolve_channel_by_id", Some(&user.user_id))?;
        let peer = self
            .peers
            .iter()
            .find(|(id, p)| {
                !p.deleted
                    && matches!(
                        p.kind,
                        PeerKind::PrivateChannel | PeerKind::Supergroup | PeerKind::PublicChannel
                    )
                    && channel_id > 0
                    && id
                        .0
                        .strip_prefix("ch:")
                        .or_else(|| id.0.strip_prefix("peer_"))
                        .and_then(|v| v.parse::<i64>().ok())
                        == Some(channel_id)
            })
            .map(|(_, p)| p)
            .ok_or(TelegramError::NotFound)?;
        if !peer.members.contains_key(&user.user_id) {
            return Err(TelegramError::NotMember);
        }
        Ok(peer.to_info())
    }
    pub(crate) fn op_resolve_public_peer(
        &mut self,
        session: &SessionToken,
        username: &str,
    ) -> Result<PeerInfo, TelegramError> {
        let user = self.auth_user(session)?;
        self.record("resolve_public_peer", Some(&user.user_id), None);
        self.check_pre_fault("resolve_public_peer", Some(&user.user_id))?;
        let lower = username.trim_start_matches('@').to_ascii_lowercase();
        let peer = self
            .peers
            .values()
            .find(|p| !p.deleted && p.username.as_deref() == Some(lower.as_str()))
            .ok_or(TelegramError::NotFound)?;
        if !peer.kind.is_supported_for_spot() {
            return Err(TelegramError::UnsupportedDirectDialog);
        }
        Ok(peer.to_info())
    }

    pub(crate) fn op_check_or_join_invite(
        &mut self,
        session: &SessionToken,
        invite_hash: &str,
        join: bool,
    ) -> Result<InviteOutcome, TelegramError> {
        let user = self.auth_user(session)?;
        self.record("check_or_join_invite", Some(&user.user_id), None);
        self.check_pre_fault("check_or_join_invite", Some(&user.user_id))?;
        let inv = self
            .invites
            .get(invite_hash)
            .ok_or(TelegramError::InviteExpiredOrRevoked)?
            .clone();
        let peer = self
            .peers
            .get(&inv.peer_id)
            .filter(|p| !p.deleted)
            .ok_or(TelegramError::NotFound)?
            .clone();
        if !peer.kind.is_supported_for_spot() {
            return Err(TelegramError::UnsupportedDirectDialog);
        }
        if peer.members.contains_key(&user.user_id) {
            return Ok(InviteOutcome::AlreadyMember(peer.to_info()));
        }
        match inv.state {
            InviteState::Expired | InviteState::Revoked => Ok(InviteOutcome::ExpiredOrRevoked),
            InviteState::RequiresApproval => {
                if !join {
                    return Ok(InviteOutcome::NeedsJoinConsent {
                        title: peer.title,
                        kind: peer.kind,
                    });
                }
                if let Some(p) = self.peers.get_mut(&inv.peer_id) {
                    p.pending_approvals.insert(user.user_id);
                }
                Ok(InviteOutcome::PendingApproval)
            }
            InviteState::Active => {
                if !join {
                    return Ok(InviteOutcome::NeedsJoinConsent {
                        title: peer.title,
                        kind: peer.kind,
                    });
                }
                self.add_member_with_rights(&inv.peer_id, &user.user_id, PeerRights::reader_only());
                let joined = self
                    .peers
                    .get(&inv.peer_id)
                    .ok_or(TelegramError::NotFound)?
                    .to_info();
                Ok(InviteOutcome::Joined(joined))
            }
        }
    }

    pub(crate) fn op_create_peer(
        &mut self,
        session: &SessionToken,
        kind: PeerKind,
        title: &str,
        about: &str,
    ) -> Result<(PeerInfo, String), TelegramError> {
        let user = self.auth_user(session)?;
        self.record("create_peer", Some(&user.user_id), None);
        let post_fault = self.check_pre_fault("create_peer", Some(&user.user_id))?;
        if !kind.is_supported_for_spot() {
            return Err(TelegramError::UnsupportedDirectDialog);
        }
        let actual = about.chars().count();
        if actual > DEFAULT_ABOUT_LIMIT {
            return Err(TelegramError::AboutTooLong {
                limit: DEFAULT_ABOUT_LIMIT,
                actual,
            });
        }
        let seq = self.alloc_seq();
        let peer_id = PeerId(format!("peer_{seq}"));
        let username = matches!(kind, PeerKind::PublicChannel).then(|| format!("spot_pub_{seq}"));
        let invite = self.seed_peer(
            peer_id.clone(),
            kind,
            title,
            about,
            username,
            &user.user_id,
            true,
        );
        if matches!(post_fault, Some(FaultKind::TimeoutAfterWrite)) {
            return Err(TelegramError::TimeoutAfterWrite);
        }
        let info = self
            .peers
            .get(&peer_id)
            .ok_or(TelegramError::NotFound)?
            .to_info();
        Ok((info, invite))
    }

    pub(crate) fn op_get_peer_info(
        &mut self,
        session: &SessionToken,
        peer_id: &PeerId,
    ) -> Result<PeerInfo, TelegramError> {
        let user = self.auth_user(session)?;
        self.record("get_peer_info", Some(&user.user_id), Some(peer_id));
        self.check_pre_fault("get_peer_info", Some(&user.user_id))?;
        let peer = self
            .peers
            .get(peer_id)
            .filter(|p| !p.deleted)
            .ok_or(TelegramError::NotFound)?;
        if !peer.kind.is_supported_for_spot() {
            return Err(TelegramError::UnsupportedDirectDialog);
        }
        if peer.pending_approvals.contains(&user.user_id) {
            return Err(TelegramError::PendingApproval);
        }
        if peer.kind != PeerKind::PublicChannel && !peer.members.contains_key(&user.user_id) {
            return Err(TelegramError::NotMember);
        }
        Ok(peer.to_info())
    }

    pub(crate) fn op_edit_peer_about(
        &mut self,
        session: &SessionToken,
        peer_id: &PeerId,
        new_about: &str,
    ) -> Result<(), TelegramError> {
        let user = self.auth_user(session)?;
        self.record("edit_peer_about", Some(&user.user_id), Some(peer_id));
        let post_fault = self.check_pre_fault("edit_peer_about", Some(&user.user_id))?;
        let peer = self
            .peers
            .get_mut(peer_id)
            .filter(|p| !p.deleted)
            .ok_or(TelegramError::NotFound)?;
        if !peer.members.contains_key(&user.user_id) {
            return Err(TelegramError::NotMember);
        }
        if !peer.rights.get(&user.user_id).is_some_and(|r| r.edit_about) {
            return Err(TelegramError::PermissionDenied {
                op: "edit_peer_about",
            });
        }
        let actual = new_about.chars().count();
        if actual > peer.about_limit {
            return Err(TelegramError::AboutTooLong {
                limit: peer.about_limit,
                actual,
            });
        }
        peer.about = new_about.to_owned();
        if matches!(post_fault, Some(FaultKind::TimeoutAfterWrite)) {
            return Err(TelegramError::TimeoutAfterWrite);
        }
        Ok(())
    }

    pub(crate) fn op_edit_peer_title(
        &mut self,
        session: &SessionToken,
        peer_id: &PeerId,
        new_title: &str,
    ) -> Result<(), TelegramError> {
        let user = self.auth_user(session)?;
        self.record("edit_peer_title", Some(&user.user_id), Some(peer_id));
        let post_fault = self.check_pre_fault("edit_peer_title", Some(&user.user_id))?;
        let peer = self
            .peers
            .get_mut(peer_id)
            .filter(|p| !p.deleted)
            .ok_or(TelegramError::NotFound)?;
        if !peer.members.contains_key(&user.user_id) {
            return Err(TelegramError::NotMember);
        }
        if !peer.rights.get(&user.user_id).is_some_and(|r| r.edit_title) {
            return Err(TelegramError::PermissionDenied {
                op: "edit_peer_title",
            });
        }
        peer.title = new_title.to_owned();
        if matches!(post_fault, Some(FaultKind::TimeoutAfterWrite)) {
            return Err(TelegramError::TimeoutAfterWrite);
        }
        Ok(())
    }

    pub(crate) fn op_delete_peer(
        &mut self,
        session: &SessionToken,
        peer_id: &PeerId,
    ) -> Result<(), TelegramError> {
        let user = self.auth_user(session)?;
        self.record("delete_peer", Some(&user.user_id), Some(peer_id));
        let post_fault = self.check_pre_fault("delete_peer", Some(&user.user_id))?;
        let peer = self
            .peers
            .get_mut(peer_id)
            .filter(|p| !p.deleted)
            .ok_or(TelegramError::NotFound)?;
        if !peer
            .rights
            .get(&user.user_id)
            .is_some_and(|r| r.delete_peer)
        {
            return Err(TelegramError::PermissionDenied { op: "delete_peer" });
        }
        peer.deleted = true;
        if matches!(post_fault, Some(FaultKind::TimeoutAfterWrite)) {
            return Err(TelegramError::TimeoutAfterWrite);
        }
        Ok(())
    }

    pub(crate) fn op_send_message(
        &mut self,
        session: &SessionToken,
        peer_id: &PeerId,
        text: &str,
        doc: Option<(&str, &str, &[u8])>,
        entities: &[crate::spot::markdown::TelegramEntity],
        thumb: Option<&[u8]>,
    ) -> Result<MessageRef, TelegramError> {
        let op = if doc.is_some() {
            "send_document"
        } else {
            "send_text"
        };
        let user = self.auth_user(session)?;
        self.record(op, Some(&user.user_id), Some(peer_id));
        let post_fault = self.check_pre_fault(op, Some(&user.user_id))?;

        let (kind, member_ids) = {
            let peer = self
                .peers
                .get(peer_id)
                .filter(|p| !p.deleted)
                .ok_or(TelegramError::NotFound)?;
            if !peer.members.contains_key(&user.user_id) {
                return Err(TelegramError::NotMember);
            }
            let allowed = peer.rights.get(&user.user_id).is_some_and(|r| {
                if doc.is_some() {
                    r.send_document
                } else {
                    r.send_text
                }
            });
            if !allowed {
                return Err(TelegramError::PermissionDenied { op });
            }
            let members: Vec<String> = peer.members.keys().cloned().collect();
            (peer.kind, members)
        };

        let seq = self.alloc_seq();
        self.clock_unix += 1;
        let date_unix = self.clock_unix;

        let doc_meta = if let Some((filename, mime_type, bytes)) = doc {
            let doc_id = DocumentId(format!("doc_{seq}"));
            self.documents_b64
                .insert(doc_id.clone(), STANDARD.encode(bytes));
            Some(DocumentMeta {
                doc_id,
                filename: filename.to_owned(),
                mime_type: mime_type.to_owned(),
                size_bytes: bytes.len(),
            })
        } else {
            None
        };

        let (shared_msg_id, per_account_msg_ids, sender_local_id) =
            if kind.uses_per_account_message_ids() {
                let mut map = BTreeMap::new();
                for uid in member_ids {
                    if let Some(u) = self.users.get_mut(&uid) {
                        let id = u.next_local_msg_id;
                        u.next_local_msg_id += 1;
                        map.insert(uid, id);
                    }
                }
                let sid = map.get(&user.user_id).copied().unwrap_or(seq);
                (None, map, sid)
            } else {
                let peer = self.peers.get_mut(peer_id).ok_or(TelegramError::NotFound)?;
                let sid = peer.next_shared_msg_id;
                peer.next_shared_msg_id += 1;
                (Some(sid), BTreeMap::new(), sid)
            };

        let doc_id = doc_meta.as_ref().map(|d| d.doc_id.clone());
        let peer = self.peers.get_mut(peer_id).ok_or(TelegramError::NotFound)?;
        peer.messages.push(MockLogicalMessage {
            thumbnail_bytes_len: thumb.map(<[u8]>::len),
            thumbnail_b64: thumb.map(|b| STANDARD.encode(b)),
            entities: entities.to_vec(),
            seq,
            author_user_id: user.user_id,
            date_unix,
            text: text.to_owned(),
            document: doc_meta,
            shared_msg_id,
            per_account_msg_ids,
            deleted: false,
        });

        if matches!(post_fault, Some(FaultKind::TimeoutAfterWrite)) {
            return Err(TelegramError::TimeoutAfterWrite);
        }
        Ok(MessageRef {
            peer_id: peer_id.clone(),
            local_msg_id: sender_local_id,
            doc_id,
        })
    }

    pub(crate) fn op_get_history_page(
        &mut self,
        session: &SessionToken,
        peer_id: &PeerId,
        before_local_id: Option<u64>,
        limit: usize,
    ) -> Result<HistoryPage, TelegramError> {
        let user = self.auth_user(session)?;
        self.record("get_history_page", Some(&user.user_id), Some(peer_id));
        self.check_pre_fault("get_history_page", Some(&user.user_id))?;
        let peer = self
            .peers
            .get(peer_id)
            .filter(|p| !p.deleted)
            .ok_or(TelegramError::NotFound)?;
        if !peer.kind.is_supported_for_spot() {
            return Err(TelegramError::UnsupportedDirectDialog);
        }
        if peer.pending_approvals.contains(&user.user_id) {
            return Err(TelegramError::PendingApproval);
        }
        let visible_from = if peer.kind == PeerKind::PublicChannel {
            peer.members.get(&user.user_id).copied().unwrap_or(0)
        } else {
            let vf = peer
                .members
                .get(&user.user_id)
                .copied()
                .ok_or(TelegramError::NotMember)?;
            if !peer
                .rights
                .get(&user.user_id)
                .is_some_and(|r| r.read_history)
            {
                return Err(TelegramError::PermissionDenied {
                    op: "get_history_page",
                });
            }
            vf
        };

        let mut visible: Vec<TelegramMessage> = peer
            .messages
            .iter()
            .filter(|m| !m.deleted && m.seq >= visible_from)
            .filter_map(|m| {
                let lid = peer.local_id_for(m, &user.user_id)?;
                if before_local_id.is_some_and(|b| lid >= b) {
                    return None;
                }
                Some(TelegramMessage {
                    entities: m.entities.clone(),
                    local_msg_id: lid,
                    date_unix: m.date_unix,
                    text: m.text.clone(),
                    document: m.document.clone(),
                })
            })
            .collect();
        visible.sort_by_key(|m| Reverse(m.local_msg_id));
        let has_more = visible.len() > limit;
        visible.truncate(limit);
        Ok(HistoryPage {
            messages: visible,
            has_more,
        })
    }

    pub(crate) fn op_get_message_by_id(
        &mut self,
        session: &SessionToken,
        peer_id: &PeerId,
        local_msg_id: u64,
    ) -> Result<Option<TelegramMessage>, TelegramError> {
        let user = self.auth_user(session)?;
        self.record("get_message_by_id", Some(&user.user_id), Some(peer_id));
        self.check_pre_fault("get_message_by_id", Some(&user.user_id))?;
        let peer = self
            .peers
            .get(peer_id)
            .filter(|p| !p.deleted)
            .ok_or(TelegramError::NotFound)?;
        if peer.pending_approvals.contains(&user.user_id) {
            return Err(TelegramError::PendingApproval);
        }
        let visible_from = if peer.kind == PeerKind::PublicChannel {
            peer.members.get(&user.user_id).copied().unwrap_or(0)
        } else {
            peer.members
                .get(&user.user_id)
                .copied()
                .ok_or(TelegramError::NotMember)?
        };
        let found = peer.messages.iter().find_map(|m| {
            if m.deleted || m.seq < visible_from {
                return None;
            }
            let lid = peer.local_id_for(m, &user.user_id)?;
            (lid == local_msg_id).then(|| TelegramMessage {
                entities: m.entities.clone(),
                local_msg_id: lid,
                date_unix: m.date_unix,
                text: m.text.clone(),
                document: m.document.clone(),
            })
        });
        Ok(found)
    }

    pub(crate) fn op_download_document(
        &mut self,
        session: &SessionToken,
        peer_id: &PeerId,
        doc_id: &DocumentId,
    ) -> Result<Vec<u8>, TelegramError> {
        let user = self.auth_user(session)?;
        self.record("download_document", Some(&user.user_id), Some(peer_id));
        self.check_pre_fault("download_document", Some(&user.user_id))?;
        let peer = self
            .peers
            .get(peer_id)
            .filter(|p| !p.deleted)
            .ok_or(TelegramError::NotFound)?;
        if peer.pending_approvals.contains(&user.user_id) {
            return Err(TelegramError::PendingApproval);
        }
        if peer.kind != PeerKind::PublicChannel && !peer.members.contains_key(&user.user_id) {
            return Err(TelegramError::NotMember);
        }
        let b64 = self
            .documents_b64
            .get(doc_id)
            .ok_or(TelegramError::NotFound)?;
        STANDARD
            .decode(b64)
            .map_err(|_| TelegramError::Internal("corrupt mock document store".into()))
    }

    pub(crate) fn op_delete_messages(
        &mut self,
        session: &SessionToken,
        peer_id: &PeerId,
        local_msg_ids: &[u64],
    ) -> Result<DeleteOutcome, TelegramError> {
        let user = self.auth_user(session)?;
        self.record("delete_messages", Some(&user.user_id), Some(peer_id));
        let post_fault = self.check_pre_fault("delete_messages", Some(&user.user_id))?;
        let forced_refused: BTreeSet<u64> = match &post_fault {
            Some(FaultKind::PartialDeleteRefusal(ids)) => ids.iter().copied().collect(),
            _ => BTreeSet::new(),
        };
        let peer = self
            .peers
            .get_mut(peer_id)
            .filter(|p| !p.deleted)
            .ok_or(TelegramError::NotFound)?;
        if !peer.members.contains_key(&user.user_id) {
            return Err(TelegramError::NotMember);
        }
        let rights = peer
            .rights
            .get(&user.user_id)
            .cloned()
            .unwrap_or_else(PeerRights::reader_only);
        let mut deleted = Vec::new();
        let mut refused = Vec::new();
        for &target_id in local_msg_ids {
            if forced_refused.contains(&target_id) {
                refused.push(target_id);
                continue;
            }
            let mut matched = false;
            for msg in &mut peer.messages {
                if msg.deleted {
                    continue;
                }
                let lid = if peer.kind.uses_per_account_message_ids() {
                    msg.per_account_msg_ids.get(&user.user_id).copied()
                } else {
                    msg.shared_msg_id
                };
                if lid == Some(target_id) {
                    matched = true;
                    let can_del = rights.delete_any_message
                        || (rights.delete_own_message && msg.author_user_id == user.user_id);
                    if can_del {
                        msg.deleted = true;
                        deleted.push(target_id);
                    } else {
                        refused.push(target_id);
                    }
                    break;
                }
            }
            if !matched {
                refused.push(target_id);
            }
        }
        if matches!(post_fault, Some(FaultKind::TimeoutAfterWrite)) {
            return Err(TelegramError::TimeoutAfterWrite);
        }
        Ok(DeleteOutcome { deleted, refused })
    }
}
