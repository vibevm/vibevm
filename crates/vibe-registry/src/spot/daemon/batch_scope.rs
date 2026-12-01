//! Task-local narrowing of the daemon's existing bounded write approval.
use super::protocol::DaemonRequest as R;
use crate::spot::transport::{PeerId, SessionToken, TelegramError};

pub(super) struct BatchScope {
    session: SessionToken,
    peer: PeerId,
}
impl BatchScope {
    pub(super) fn new(session: &SessionToken, peer: &PeerId) -> Self {
        Self {
            session: session.clone(),
            peer: peer.clone(),
        }
    }
    pub(super) fn validate_limits(writes: usize, ttl: u64) -> Result<u8, TelegramError> {
        if !(1..=16).contains(&writes) || !(1..=60).contains(&ttl) {
            return Err(denied());
        }
        u8::try_from(writes).map_err(|_| denied())
    }
    pub(super) fn validate_target(
        &self,
        session: &SessionToken,
        peer: &PeerId,
    ) -> Result<(), TelegramError> {
        if self.session.0 != session.0 || self.peer != *peer {
            return Err(denied());
        }
        Ok(())
    }
    pub(super) fn validate(&self, request: &R) -> Result<(), TelegramError> {
        match request {
            R::SendDocument(s, p, ..)
            | R::SendDocumentFormatted(s, p, ..)
            | R::SendDocumentWithThumb(s, p, ..)
            | R::EditMessageDocument(s, p, ..)
            | R::EditPeerAbout(s, p, ..) => self.validate_target(s, p),
            // No nested approval, destructive cleanup, or unrelated writes on this child.
            _ if super::rpc::write_target(request).is_some() => Err(denied()),
            R::Status
            | R::Shutdown
            | R::BindAccountSession(..)
            | R::StartLogin(..)
            | R::CompleteLogin(..)
            | R::StartQrLogin
            | R::PollQrLogin(..)
            | R::CompleteQrLogin2fa(..)
            | R::CancelQrLogin(..) => Err(denied()),
            _ => Ok(()),
        }
    }
}
fn denied() -> TelegramError {
    TelegramError::WriteConfirmationDenied(
        "batch scope target, operation, or limit rejected".into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn scope() -> BatchScope {
        BatchScope::new(&SessionToken("s".into()), &PeerId("p".into()))
    }
    #[test]
    fn limits_reject_instead_of_truncating_or_extending() {
        for (writes, ttl) in [(0, 60), (17, 60), (usize::MAX, 60), (1, 0), (1, 61)] {
            assert!(BatchScope::validate_limits(writes, ttl).is_err());
        }
        assert_eq!(BatchScope::validate_limits(16, 60).unwrap(), 16);
    }
    #[test]
    fn confines_writes_to_batch_operations_and_principal() {
        let send = |s: &str, p: &str| {
            R::SendDocument(
                SessionToken(s.into()),
                PeerId(p.into()),
                "p.png".into(),
                "image/png".into(),
                "".into(),
                "".into(),
            )
        };
        assert!(scope().validate(&send("s", "p")).is_ok());
        assert!(scope().validate(&send("other", "p")).is_err());
        assert!(scope().validate(&send("s", "other")).is_err());
        let s = SessionToken("s".into());
        let p = PeerId("p".into());
        assert!(
            scope()
                .validate(&R::EditPeerAbout(s.clone(), p.clone(), "pointer".into()))
                .is_ok()
        );
        for r in [
            R::SendText(s.clone(), p.clone(), "unrelated".into()),
            R::DeleteMessages(s.clone(), p.clone(), vec![1]),
            R::EditPeerTitle(s.clone(), p.clone(), "title".into()),
            R::RequestWriteScope {
                session: s,
                peer: Some(p),
                max_writes: 1,
                ttl_secs: 1,
                allow_create: false,
            },
            R::Shutdown,
        ] {
            assert!(scope().validate(&r).is_err());
        }
    }
}
