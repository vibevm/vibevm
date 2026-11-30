//! Mock document replacement preserves message identity and checks membership and ownership.
use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
impl MockState {
    fn editable_index(
        &self,
        p: &PeerId,
        id: u64,
        user: &str,
        op: &'static str,
    ) -> Result<usize, TelegramError> {
        let peer = self
            .peers
            .get(p)
            .filter(|p| !p.deleted)
            .ok_or(TelegramError::NotFound)?;
        if !peer.members.contains_key(user) {
            return Err(TelegramError::NotMember);
        }
        let index = peer
            .messages
            .iter()
            .position(|msg| !msg.deleted && peer.local_id_for(msg, user) == Some(id))
            .ok_or(TelegramError::NotFound)?;
        if peer.messages[index].author_user_id != user
            || !peer.rights.get(user).is_some_and(|r| r.send_document)
        {
            return Err(TelegramError::PermissionDenied { op });
        }
        Ok(index)
    }
    pub(super) fn edit_caption(
        &mut self,
        s: &SessionToken,
        p: &PeerId,
        id: u64,
        c: &str,
        e: &[crate::spot::markdown::TelegramEntity],
    ) -> Result<(), TelegramError> {
        super::entities::to_wire(c, e)?;
        let user = self.auth_user(s)?.user_id;
        let op = "edit_message_caption";
        self.record(op, Some(&user), Some(p));
        let fault = self.check_pre_fault(op, Some(&user))?;
        let ix = self.editable_index(p, id, &user, op)?;
        let msg = &mut self
            .peers
            .get_mut(p)
            .ok_or(TelegramError::NotFound)?
            .messages[ix];
        if msg.document.is_none() {
            return Err(TelegramError::NotFound);
        }
        msg.text = c.into();
        msg.entities = e.to_vec();
        if matches!(fault, Some(FaultKind::TimeoutAfterWrite)) {
            return Err(TelegramError::TimeoutAfterWrite);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn edit_doc(
        &mut self,
        s: &SessionToken,
        p: &PeerId,
        id: u64,
        n: &str,
        m: &str,
        b: &[u8],
        c: &str,
    ) -> Result<TelegramMessage, TelegramError> {
        let user = self.auth_user(s)?.user_id;
        self.record("edit_message_document", Some(&user), Some(p));
        let fault = self.check_pre_fault("edit_message_document", Some(&user))?;
        let index = self.editable_index(p, id, &user, "edit_message_document")?;
        let doc = DocumentId(format!("doc_{}", self.alloc_seq()));
        self.documents_b64.insert(doc.clone(), STANDARD.encode(b));
        let msg = &mut self
            .peers
            .get_mut(p)
            .ok_or(TelegramError::NotFound)?
            .messages[index];
        msg.document = Some(DocumentMeta {
            doc_id: doc,
            filename: n.into(),
            mime_type: m.into(),
            size_bytes: b.len(),
        });
        msg.text = c.into();
        msg.entities.clear();
        msg.thumbnail_bytes_len = None;
        msg.thumbnail_b64 = None;
        if matches!(fault, Some(FaultKind::TimeoutAfterWrite)) {
            return Err(TelegramError::TimeoutAfterWrite);
        }
        self.op_get_message_by_id(s, p, id)?
            .ok_or(TelegramError::NotFound)
    }
}
