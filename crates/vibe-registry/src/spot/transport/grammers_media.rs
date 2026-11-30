//! Live Telegram document uploads and in-place replacement.
use super::*;
use crate::spot::transport::{flood::retry_flood_wait_async, transfer::ProgressReader};
async fn upload(
    client: &Client,
    b: &[u8],
    name: &str,
) -> Result<grammers_client::media::Uploaded, TelegramError> {
    retry_flood_wait_async(async || {
        client
            .upload_stream(&mut ProgressReader::new(b, name), b.len(), name.into())
            .await
            .map_err(|e| {
                e.into_inner()
                    .and_then(|e| e.downcast::<grammers_mtsender::InvocationError>().ok())
                    .map(|e| map_invocation_error("upload_document", *e))
                    .unwrap_or_else(|| TelegramError::Internal("document upload failed".into()))
            })
    })
    .await
}
async fn edit(
    client: &Client,
    peer: grammers_session::types::PeerRef,
    id: i32,
    input: InputMessage,
) -> Result<(), TelegramError> {
    retry_flood_wait_async(async || {
        client
            .edit_message(peer, id, input.clone())
            .await
            .map_err(|e| match e {
                grammers_mtsender::InvocationError::Rpc(_) => {
                    map_invocation_error("edit_message_document", e)
                }
                _ => TelegramError::TimeoutAfterWrite,
            })
    })
    .await
}
impl GrammersTransport {
    pub(super) fn replace_caption(
        &self,
        s: &SessionToken,
        p: &PeerId,
        id: u64,
        c: &str,
        e: &[crate::spot::markdown::TelegramEntity],
    ) -> Result<(), TelegramError> {
        let entities = crate::spot::transport::entities::to_wire(c, e)?;
        let peer = DecodedLivePeer::parse(p)?.to_peer_ref()?;
        let id = i32::try_from(id).map_err(|_| TelegramError::NotFound)?;
        self.with_session(s, async |client, _| {
            edit(
                &client,
                peer,
                id,
                InputMessage::new().text(c).fmt_entities(entities),
            )
            .await
        })
    }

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
        let entities = crate::spot::transport::entities::to_wire(caption, entities)?;
        let peer_ref = DecodedLivePeer::parse(peer_id)?.to_peer_ref()?;
        self.with_session(session, async |client, _| {
            let uploaded = upload(&client, bytes, filename).await?;
            // ALWAYS send as an original document (NEVER as a recompressed photo)!
            let input = InputMessage::new()
                .text(caption)
                .fmt_entities(entities)
                .mime_type(mime_type)
                .document(uploaded);
            let input = if let Some(b) = thumb {
                let u = upload(&client, b, "thumb.jpg").await?;
                input.thumbnail(u)
            } else {
                input
            };
            let sent = retry_flood_wait_async(async || {
                client
                    .send_message(peer_ref, input.clone())
                    .await
                    .map_err(|e| map_invocation_error("send_document", e))
            })
            .await?;
            let local_msg_id = u64::try_from(sent.id()).unwrap_or(0);
            Ok(MessageRef {
                peer_id: peer_id.clone(),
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
            let u = upload(&client, b, n).await?;
            let input = InputMessage::new().text(c).mime_type(m).document(u);
            edit(&client, peer, mid, input).await?;
            Ok(())
        })?;
        self.get_message_by_id(s, p, id)
            .map_err(|_| TelegramError::TimeoutAfterWrite)?
            .ok_or(TelegramError::TimeoutAfterWrite)
    }
}
