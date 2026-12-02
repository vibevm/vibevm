//! Single-use authorization ledger. No transport calls or interactive UI occur under its lock.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-RIGHTS");
use super::protocol::WriteOpKind;
use crate::spot::transport::{PeerId, TelegramError};
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

const WINDOW: Duration = Duration::from_secs(60);
const MAX_PENDING: usize = 256;
fn denied() -> TelegramError {
    TelegramError::WriteConfirmationDenied("invalid, expired, or exhausted approval".into())
}
fn token() -> Result<String, TelegramError> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|_| denied())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// The caller of the ledger must resolve the principal server-side and include the complete
/// typed request (including payload bytes, not its display summary) in the request digest.
#[derive(Clone, Eq, PartialEq)]
pub struct WriteBinding {
    pub account: String,
    pub session_digest: [u8; 32],
    pub request_digest: [u8; 32],
    pub requires_pin: bool,
}
struct Pending {
    binding: WriteBinding,
    expires: Instant,
}
struct Scope {
    account: String,
    session_digest: [u8; 32],
    expires: Instant,
    left: u8,
    peer: Option<PeerId>,
    create: bool,
    pin_verified: bool,
}
#[derive(Default)]
struct Inner {
    pending: HashMap<String, Pending>,
    scopes: HashMap<String, Scope>,
}
impl Inner {
    fn prune(&mut self, now: Instant) {
        self.pending.retain(|_, v| v.expires > now);
        self.scopes.retain(|_, v| v.expires > now && v.left > 0);
    }
}
#[derive(Default)]
pub struct ApprovalLedger(Mutex<Inner>);
impl ApprovalLedger {
    pub fn challenge(&self, binding: WriteBinding) -> Result<String, TelegramError> {
        let now = Instant::now();
        let mut state = self.0.lock().map_err(|_| denied())?;
        state.prune(now);
        if state.pending.len() >= MAX_PENDING {
            return Err(denied());
        }
        let id = token()?;
        state.pending.insert(
            id.clone(),
            Pending {
                binding,
                expires: now + WINDOW,
            },
        );
        Ok(id)
    }
    /// A rejected operation or incorrect PIN consumes the challenge too.
    pub fn consume(
        &self,
        id: &str,
        current: &WriteBinding,
        pin: Option<&str>,
        verify: impl FnOnce(&str, &str) -> bool,
    ) -> Result<(), TelegramError> {
        let pending = {
            let mut state = self.0.lock().map_err(|_| denied())?;
            state.pending.remove(id).ok_or_else(denied)?
        };
        if pending.expires <= Instant::now() || pending.binding != *current {
            return Err(denied());
        }
        if current.requires_pin && !pin.is_some_and(|p| verify(&current.account, p)) {
            return Err(denied());
        }
        Ok(())
    }
    /// Call only after independent approval of these exact scope parameters.
    pub fn grant_scope(
        &self,
        b: &WriteBinding,
        peer: Option<PeerId>,
        create: bool,
        writes: u8,
        ttl: Duration,
    ) -> Result<String, TelegramError> {
        if !(1..=16).contains(&writes) || ttl.is_zero() || ttl > WINDOW || peer.is_none() != create
        {
            return Err(denied());
        }
        let mut state = self.0.lock().map_err(|_| denied())?;
        let now = Instant::now();
        state.prune(now);
        if state.scopes.len() >= MAX_PENDING {
            return Err(denied());
        }
        let id = token()?;
        state.scopes.insert(
            id.clone(),
            Scope {
                account: b.account.clone(),
                session_digest: b.session_digest,
                expires: now + ttl,
                left: writes,
                peer,
                create,
                pin_verified: b.requires_pin,
            },
        );
        Ok(id)
    }
    pub fn use_scope(
        &self,
        id: &str,
        b: &WriteBinding,
        peer: Option<&PeerId>,
        kind: WriteOpKind,
    ) -> Result<(), TelegramError> {
        if kind.destructive() {
            return Err(denied());
        }
        let mut state = self.0.lock().map_err(|_| denied())?;
        state.prune(Instant::now());
        let scope = state.scopes.get_mut(id).ok_or_else(denied)?;
        if scope.account != b.account
            || scope.session_digest != b.session_digest
            || b.requires_pin && !scope.pin_verified
            || scope.peer.as_ref() != peer
            || scope.create != (kind == WriteOpKind::CreatePeer)
        {
            return Err(denied());
        }
        scope.left -= 1;
        Ok(())
    }
}

pub enum GateDecision {
    Approved,
    Denied(String),
    RequireTtyChallenge,
}
/// Implemented by the daemon's presentation boundary, never selected by a request.
/// ```
/// use vibe_registry::spot::daemon::{TtyChallengeGate,WriteConfirmGate};
/// let _: &dyn WriteConfirmGate = &TtyChallengeGate;
/// ```
pub trait WriteConfirmGate: Send + Sync {
    fn confirm_write(&self, summary: &super::WriteOpSummary, requires_pin: bool) -> GateDecision;
}
pub struct TtyChallengeGate;
impl WriteConfirmGate for TtyChallengeGate {
    fn confirm_write(&self, _: &super::WriteOpSummary, _: bool) -> GateDecision {
        GateDecision::RequireTtyChallenge
    }
}
pub struct DenyAllWriteGate;
impl WriteConfirmGate for DenyAllWriteGate {
    fn confirm_write(&self, _: &super::WriteOpSummary, _: bool) -> GateDecision {
        GateDecision::Denied("lockdown".into())
    }
}
