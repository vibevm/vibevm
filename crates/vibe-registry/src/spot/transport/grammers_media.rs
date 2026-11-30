//! Live Telegram document uploads and in-place replacement.
use super::*;
impl GrammersTransport {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn upload_with_thumb(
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
        if thumb.is_some_and(|b| b.len() > crate::spot::wire::image_convert::MAX_THUMB) {
            return Err(TelegramError::Internal("thumbnail too large".into()));
        }
        let thumb = thumb.map(Vec::from);
        let entities = crate::spot::transport::entities::to_wire(caption, entities)?;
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
            let input = InputMessage::new()
                .text(caption)
                .fmt_entities(entities)
                .mime_type(mime_type)
                .document(uploaded);
            let input = if let Some(b) = thumb {
                let len = b.len();
                let u = client
                    .upload_stream(&mut Cursor::new(b), len, "thumb.jpg".into())
                    .await
                    .map_err(|_| TelegramError::Internal("thumbnail upload failed".into()))?;
                input.thumbnail(u)
            } else {
                input
            };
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

    #[allow(clippy::too_many_arguments)]
    pub(super) fn replace_document(
        &self,
        s: &SessionToken,
        p: &PeerId,
        id: u64,
        n: &str,
        m: &str,
        b: &[u8],
        c: &str,
    ) -> Result<TelegramMessage, TelegramError> {
        let peer = DecodedLivePeer::parse(p)?.to_peer_ref()?;
        let mid = i32::try_from(id).map_err(|_| TelegramError::NotFound)?;
        self.with_session(s, async |client, _| {
            let u = client
                .upload_stream(&mut Cursor::new(b), b.len(), n.into())
                .await
                .map_err(|_| TelegramError::Internal("upload failed before edit".into()))?;
            client
                .edit_message(
                    peer,
                    mid,
                    InputMessage::new().text(c).mime_type(m).document(u),
                )
                .await
                .map_err(|e| match e {
                    grammers_mtsender::InvocationError::Rpc(_) => {
                        map_invocation_error("edit_message_document", e)
                    }
                    _ => TelegramError::TimeoutAfterWrite,
                })?;
            Ok(())
        })?;
        self.get_message_by_id(s, p, id)
            .map_err(|_| TelegramError::TimeoutAfterWrite)?
            .ok_or(TelegramError::TimeoutAfterWrite)
    }
}
