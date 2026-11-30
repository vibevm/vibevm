//! Synthetic, scriptable approval state for isolated Telegram fixtures.
use super::*;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Script {
    user: Option<String>,
    wait: u32,
    refresh: bool,
    polled: u32,
    rotation: u32,
    needs_password: bool,
}
impl MockState {
    pub fn configure_qr_login_script(
        &mut self,
        user: &str,
        waiting_polls: u32,
        refresh_once: bool,
    ) {
        self.qr_script = Some(Script {
            user: Some(user.into()),
            wait: waiting_polls,
            refresh: refresh_once,
            ..Default::default()
        });
    }
    fn waiting(&self, id: &QrLoginChallengeId, rotation: u32) -> QrLoginState {
        QrLoginState::Waiting(QrLoginToken {
            token_b64url: format!("mock_{}_{rotation}", id.0),
            expires_unix: self.clock_unix + 60,
        })
    }
    pub(super) fn qr_start(&mut self) -> Result<(QrLoginChallengeId, QrLoginState), TelegramError> {
        self.record("start_qr_login", None, None);
        let id = QrLoginChallengeId(format!("qr_{}", self.alloc_seq()));
        self.qr_pending
            .insert(id.0.clone(), self.qr_script.clone().unwrap_or_default());
        let state = self.waiting(&id, 0);
        Ok((id, state))
    }
    pub(super) fn qr_poll(
        &mut self,
        id: &QrLoginChallengeId,
    ) -> Result<QrLoginState, TelegramError> {
        self.record("poll_qr_login", None, None);
        let s = self
            .qr_pending
            .get_mut(&id.0)
            .ok_or(TelegramError::InvalidCode)?;
        s.polled = s.polled.saturating_add(1);
        if s.refresh && s.polled == 1 {
            s.rotation += 1;
        }
        if s.user.is_none() || s.polled <= s.wait {
            let r = s.rotation;
            return Ok(self.waiting(id, r));
        }
        let user = s.user.clone().ok_or(TelegramError::NotFound)?;
        if self
            .users
            .get(&user)
            .ok_or(TelegramError::NotFound)?
            .password_2fa
            .is_some()
        {
            s.needs_password = true;
            return Ok(QrLoginState::Password2faRequired);
        }
        let (session, info) = self.qr_finish(id, &user)?;
        Ok(QrLoginState::Authorized { session, info })
    }
    pub(super) fn qr_password(
        &mut self,
        id: &QrLoginChallengeId,
        pw: &str,
    ) -> Result<(SessionToken, AccountInfo), TelegramError> {
        let state = self
            .qr_pending
            .get(&id.0)
            .filter(|s| s.needs_password)
            .ok_or(TelegramError::InvalidCode)?;
        let user = state.user.clone().ok_or(TelegramError::NotFound)?;
        if self
            .users
            .get(&user)
            .and_then(|u| u.password_2fa.as_deref())
            != Some(pw)
        {
            return Err(TelegramError::InvalidPassword);
        }
        self.qr_finish(id, &user)
    }
    fn qr_finish(
        &mut self,
        id: &QrLoginChallengeId,
        user: &str,
    ) -> Result<(SessionToken, AccountInfo), TelegramError> {
        let display_name = self
            .users
            .get(user)
            .ok_or(TelegramError::NotFound)?
            .display_name
            .clone();
        let token = SessionToken(format!("sess_qr_{}", self.alloc_seq()));
        self.sessions.insert(
            token.0.clone(),
            super::mock_state::MockSession {
                user_id: user.into(),
                revoked: false,
            },
        );
        self.qr_pending.remove(&id.0);
        Ok((
            token,
            AccountInfo {
                username: self.users.get(user).and_then(|u| u.username.clone()),
                user_id: user.into(),
                display_name,
            },
        ))
    }
    pub(super) fn qr_cancel(&mut self, id: &QrLoginChallengeId) {
        self.qr_pending.remove(&id.0);
        self.record("cancel_qr_login", None, None);
    }
}
impl MockTelegramServer {
    pub fn approve_qr_login(
        &self,
        id: &QrLoginChallengeId,
        user: &str,
    ) -> Result<(), TelegramError> {
        self.with_state(|s| {
            if !s.users.contains_key(user) {
                return Err(TelegramError::NotFound);
            }
            let p = s
                .qr_pending
                .get_mut(&id.0)
                .ok_or(TelegramError::InvalidCode)?;
            p.user = Some(user.into());
            p.wait = 0;
            Ok(())
        })?
    }
}
