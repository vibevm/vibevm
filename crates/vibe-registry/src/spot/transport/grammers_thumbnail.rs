use super::*;
use grammers_client::media::{Media, PhotoSize};

impl GrammersTransport {
    pub(super) fn read_thumbnail(
        &self,
        session: &SessionToken,
        peer: &PeerId,
        id: u64,
        limit: usize,
    ) -> Result<Option<Vec<u8>>, TelegramError> {
        let peer = DecodedLivePeer::parse(peer)?.to_peer_ref()?;
        let id = i32::try_from(id).map_err(|_| TelegramError::NotFound)?;
        self.with_read_session(session, async |client, _| {
            let list = retry_flood_wait_async(async || {
                client
                    .get_messages_by_id(peer, &[id])
                    .await
                    .map_err(|e| map_invocation_error("thumbnail", e))
            })
            .await?;
            let msg = list
                .into_iter()
                .next()
                .flatten()
                .ok_or(TelegramError::NotFound)?;
            let Some(Media::Document(doc)) = msg.media() else {
                return Ok(None);
            };
            let thumb = doc
                .thumbs()
                .into_iter()
                .filter(|t| t.size() > 0 && t.size() <= limit)
                .filter_map(|t| {
                    let (w, h) = match &t {
                        PhotoSize::Size(s) => (s.width, s.height),
                        PhotoSize::Cached(s) => (s.width, s.height),
                        PhotoSize::Progressive(s) => (s.width, s.height),
                        _ => return None,
                    };
                    (w > 0 && h > 0).then_some((i64::from(w) * i64::from(h), t))
                })
                .max_by_key(|(area, _)| *area)
                .map(|(_, t)| t);
            let Some(thumb) = thumb else { return Ok(None) };
            let mut download = client.iter_download(&thumb);
            let mut chunks = 0i32;
            let mut out = Vec::new();
            while let Some(chunk) = retry_flood_wait_async(async || match download.next().await {
                Ok(v) => Ok(v),
                Err(e) => {
                    download = client.iter_download(&thumb).skip_chunks(chunks);
                    Err(map_invocation_error("thumbnail", e))
                }
            })
            .await?
            {
                if chunk.len() > limit.saturating_sub(out.len()) {
                    return Err(TelegramError::Internal(
                        "thumbnail exceeds size limit".into(),
                    ));
                }
                chunks = chunks
                    .checked_add(1)
                    .ok_or_else(|| TelegramError::Internal("too many thumbnail chunks".into()))?;
                out.extend_from_slice(&chunk);
            }
            Ok(Some(out))
        })
    }
}
