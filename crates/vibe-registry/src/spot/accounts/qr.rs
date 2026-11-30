//! QR enrollment is committed only after server-side session verification.
use super::*;
use crate::spot::transport::QrLoginState;
impl AccountManager {
    pub fn login_qr_interactive(
        &self,
        alias: Option<&str>,
        prompt: &mut dyn QrLoginPrompt,
        t: &dyn TelegramTransport,
    ) -> Result<PinnedAccount, SpotAccountError> {
        if let Some(alias) = alias {
            validate_alias(alias)?;
        }
        let (id, mut state) = t.start_qr_login()?;
        let result = (|| {
            let mut previous = None;
            let mut attempts = 0;
            for _ in 0..180 {
                state = match state {
                    QrLoginState::Waiting(token) => {
                        if previous.as_ref() != Some(&token.token_b64url) {
                            prompt.show_qr_code(
                                &token.login_uri(),
                                token.expires_unix,
                                previous.is_some(),
                            )?;
                            previous = Some(token.token_b64url);
                        }
                        if !prompt.wait_poll_or_cancelled()? {
                            return Err(SpotAccountError::Cancelled);
                        }
                        t.poll_qr_login(&id)?
                    }
                    QrLoginState::Password2faRequired => {
                        let pw = prompt
                            .prompt_2fa_password()?
                            .filter(|p| !p.is_empty())
                            .ok_or(SpotAccountError::Cancelled)?;
                        attempts += 1;
                        match t.complete_qr_login_2fa(&id, &pw) {
                            Ok((session, info)) => QrLoginState::Authorized { session, info },
                            Err(TelegramError::InvalidPassword) if attempts < 3 => {
                                QrLoginState::Password2faRequired
                            }
                            Err(e) => return Err(e.into()),
                        }
                    }
                    QrLoginState::Authorized { session, info } => {
                        let verified = t.check_session(&session)?;
                        if verified.user_id != info.user_id {
                            return Err(TelegramError::SessionRevoked.into());
                        }
                        return self.register_logged_in_account(alias, session, verified);
                    }
                };
            }
            Err(SpotAccountError::Cancelled)
        })();
        if result.is_err() {
            t.cancel_qr_login(&id);
        }
        result
    }
}
