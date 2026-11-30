use super::{MockState, PeerId, PeerKind, SessionToken, TelegramError};
use base64::{Engine, engine::general_purpose::STANDARD};

impl MockState {
    pub(crate) fn op_thumbnail(
        &mut self,
        session: &SessionToken,
        peer_id: &PeerId,
        id: u64,
        limit: usize,
    ) -> Result<Option<Vec<u8>>, TelegramError> {
        let user = self.auth_user(session)?;
        self.record(
            "download_message_thumbnail",
            Some(&user.user_id),
            Some(peer_id),
        );
        self.check_pre_fault("download_message_thumbnail", Some(&user.user_id))?;
        let peer = self
            .peers
            .get(peer_id)
            .filter(|p| !p.deleted)
            .ok_or(TelegramError::NotFound)?;
        if peer.pending_approvals.contains(&user.user_id) {
            return Err(TelegramError::PendingApproval);
        }
        let visible = if peer.kind == PeerKind::PublicChannel {
            peer.members.get(&user.user_id).copied().unwrap_or(0)
        } else {
            peer.members
                .get(&user.user_id)
                .copied()
                .ok_or(TelegramError::NotMember)?
        };
        let message = peer
            .messages
            .iter()
            .find(|m| {
                !m.deleted && m.seq >= visible && peer.local_id_for(m, &user.user_id) == Some(id)
            })
            .ok_or(TelegramError::NotFound)?;
        let Some(encoded) = &message.thumbnail_b64 else {
            return Ok(None);
        };
        if encoded.len() > limit.saturating_add(2) / 3 * 4 {
            return Err(TelegramError::Internal(
                "thumbnail exceeds size limit".into(),
            ));
        }
        let bytes = STANDARD
            .decode(encoded)
            .map_err(|_| TelegramError::Internal("corrupt mock thumbnail".into()))?;
        if bytes.len() > limit {
            return Err(TelegramError::Internal(
                "thumbnail exceeds size limit".into(),
            ));
        }
        Ok(Some(bytes))
    }
}
