//! Single exhaustive dispatch; write classification has no default arm.
use super::protocol::*;
use crate::spot::transport::*;
use DaemonRequest::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::Value;
pub(super) fn write_target(
    r: &DaemonRequest,
) -> Option<(&SessionToken, Option<&PeerId>, WriteOpKind)> {
    use WriteOpKind as K;
    Some(match r {
        EditMessageDocument(s, p, ..) => (s, Some(p), K::EditMessageDocument),
        SendDocumentWithThumb(s, p, ..)
        | SendDocument(s, p, ..)
        | SendDocumentFormatted(s, p, ..) => (s, Some(p), K::SendDocument),
        SendText(s, p, ..) => (s, Some(p), K::SendText),
        EditPeerAbout(s, p, ..) => (s, Some(p), K::EditPeerAbout),
        EditPeerTitle(s, p, ..) => (s, Some(p), K::EditPeerTitle),
        SetChannelUsername(s, p, ..) => (s, Some(p), K::SetChannelUsername),
        CreatePeer(s, ..) => (s, None, K::CreatePeer),
        JoinInvite(s, ..) => (s, None, K::JoinInvite),
        DeleteMessages(s, p, ..) => (s, Some(p), K::DeleteMessages),
        DeletePeer(s, p) => (s, Some(p), K::DeletePeer),
        RevokeSession(s) => (s, None, K::RevokeSession),
        RequestWriteScope {
            session,
            peer,
            allow_create,
            ..
        } => (
            session,
            peer.as_ref(),
            if *allow_create {
                K::CreatePeer
            } else {
                K::SendDocument
            },
        ),
        Status
        | Shutdown
        | CheckSession(_)
        | BindAccountSession(..)
        | ResolvePublicPeer(..)
        | ResolveChannelById(..)
        | CheckInvite(..)
        | GetPeerInfo(..)
        | GetHistoryPage(..)
        | GetMessageById(..)
        | DownloadDocument(..)
        | DownloadDocumentLimited(..)
        | StartLogin(_)
        | CompleteLogin(..)
        | StartQrLogin
        | PollQrLogin(_)
        | CompleteQrLogin2fa(..)
        | CancelQrLogin(_) => return None,
    })
}
pub(super) fn dispatch(
    t: &dyn TelegramTransport,
    r: DaemonRequest,
) -> Result<Value, TelegramError> {
    macro_rules! answer {
        ($e:expr) => {
            serde_json::to_value($e)
                .map_err(|_| TelegramError::Internal("cannot encode reply".into()))
        };
    }
    use crate::spot::progress::{Phase, emit};
    match &r {
        ResolveChannelById(..) | ResolvePublicPeer(..) | CheckInvite(..) | JoinInvite(..) => {
            emit(Phase::Resolve)
        }
        GetHistoryPage(..) => emit(Phase::Index),
        GetMessageById(..) => emit(Phase::Message),
        DownloadDocument(..) | DownloadDocumentLimited(..) => emit(Phase::Download),
        _ => {}
    }
    match r {
        CheckSession(s) => answer!(t.check_session(&s)?),
        ResolvePublicPeer(s, u) => answer!(t.resolve_public_peer(&s, &u)?),
        ResolveChannelById(s, id) => answer!(t.resolve_channel_by_id(&s, id)?),
        CheckInvite(s, h) => answer!(t.check_or_join_invite(&s, &h, false)?),
        JoinInvite(s, h) => answer!(t.check_or_join_invite(&s, &h, true)?),
        GetPeerInfo(s, p) => answer!(t.get_peer_info(&s, &p)?),
        GetHistoryPage(s, p, b, l) => answer!(t.get_history_page(&s, &p, b, l.min(100))?),
        GetMessageById(s, p, id) => answer!(t.get_message_by_id(&s, &p, id)?),
        DownloadDocument(s, p, d) => answer!(STANDARD.encode(t.download_document_limited(
            &s,
            &p,
            &d,
            MAX_FRAME_BYTES / 4 * 3 - 1024
        )?)),
        DownloadDocumentLimited(s, p, d, l) => answer!(STANDARD.encode(
            t.download_document_limited(&s, &p, &d, l.min(MAX_FRAME_BYTES / 4 * 3 - 1024))?
        )),
        StartLogin(p) => answer!(t.start_login(&p)?),
        CompleteLogin(c, code, p) => answer!(t.complete_login(&c, &code, p.as_deref())?),
        StartQrLogin => {
            let (id, state) = t.start_qr_login()?;
            answer!((id.0, QrWire::from(state)))
        }
        PollQrLogin(i) => answer!(QrWire::from(t.poll_qr_login(&QrLoginChallengeId(i))?)),
        CompleteQrLogin2fa(i, p) => answer!(t.complete_qr_login_2fa(&QrLoginChallengeId(i), &p)?),
        CancelQrLogin(i) => {
            t.cancel_qr_login(&QrLoginChallengeId(i));
            Ok(Value::Null)
        }
        SendDocument(s, p, n, m, b, c) => answer!(
            t.send_document(
                &s,
                &p,
                &n,
                &m,
                &STANDARD
                    .decode(b)
                    .map_err(|_| TelegramError::Internal("invalid document".into()))?,
                &c
            )?
        ),
        SendDocumentFormatted(s, p, n, m, b, c, entities) => answer!(
            t.send_document_formatted(
                &s,
                &p,
                &n,
                &m,
                &STANDARD
                    .decode(b)
                    .map_err(|_| TelegramError::Internal("invalid document".into()))?,
                &c,
                &entities
            )?
        ),
        SendDocumentWithThumb(s, p, n, m, b, c, e, h) => {
            if h.len() > 256 * 1024 {
                return Err(TelegramError::Internal(
                    "thumbnail exceeds IPC limit".into(),
                ));
            }
            let thumb = STANDARD
                .decode(h)
                .map_err(|_| TelegramError::Internal("invalid thumbnail".into()))?;
            answer!(
                t.send_document_with_thumb(
                    &s,
                    &p,
                    &n,
                    &m,
                    &STANDARD
                        .decode(b)
                        .map_err(|_| TelegramError::Internal("invalid document".into()))?,
                    &c,
                    &e,
                    Some(&thumb)
                )?
            )
        }
        EditMessageDocument(s, p, id, n, m, b, c) => answer!(
            t.edit_message_document(
                &s,
                &p,
                id,
                &n,
                &m,
                &STANDARD
                    .decode(b)
                    .map_err(|_| TelegramError::Internal("invalid document".into()))?,
                &c
            )?
        ),
        SendText(s, p, v) => answer!(t.send_text(&s, &p, &v)?),
        EditPeerAbout(s, p, v) => {
            t.edit_peer_about(&s, &p, &v)?;
            Ok(Value::Null)
        }
        EditPeerTitle(s, p, v) => {
            t.edit_peer_title(&s, &p, &v)?;
            Ok(Value::Null)
        }
        SetChannelUsername(s, p, v) => {
            crate::spot::progress::emit(crate::spot::progress::Phase::ChannelHandle);
            answer!(t.set_channel_username(&s, &p, &v)?)
        }
        CreatePeer(s, k, n, a) => answer!(t.create_peer(&s, k, &n, &a)?),
        DeleteMessages(s, p, ids) => answer!(t.delete_messages(&s, &p, &ids)?),
        DeletePeer(s, p) => {
            t.delete_peer(&s, &p)?;
            Ok(Value::Null)
        }
        RevokeSession(s) => {
            t.revoke_session(&s)?;
            Ok(Value::Null)
        }
        BindAccountSession(..) | RequestWriteScope { .. } | Status | Shutdown => Err(
            TelegramError::Internal("management dispatch mismatch".into()),
        ),
    }
}
