//! Live phone and password challenges.
use super::*;
use grammers_session::Session;
impl Drop for PendingLogin {
    fn drop(&mut self) {
        self.runner.abort();
    }
}
impl GrammersTransport {
    pub(super) fn phone_start(&self, phone: &str) -> Result<AuthChallenge, TelegramError> {
        let store = Arc::new(GrammersSessionStore::default());
        let api_id = self.api.api_id;
        let api_hash = self.api.api_hash.clone();
        let phone = phone.to_string();
        let challenge_id = random_challenge_id()?;

        let (pending, delivery_hint) = self.runtime.block_on(async move {
            let pool = SenderPool::new(store.clone(), api_id);
            let handle = pool.handle.clone();
            let client = Client::new(pool.handle);
            let runner = tokio::spawn(async move {
                let _ = pool.runner.run().await;
            });
            let mut pending = PendingLogin {
                store,
                client,
                runner,
                phone,
                code_hash: String::new(),
                password_token: None,
            };
            let request = tl::functions::auth::SendCode {
                phone_number: pending.phone.clone(),
                api_id,
                api_hash,
                settings: tl::types::CodeSettings {
                    allow_flashcall: false,
                    current_number: false,
                    allow_app_hash: false,
                    allow_missed_call: false,
                    allow_firebase: false,
                    logout_tokens: None,
                    token: None,
                    app_sandbox: None,
                    unknown_number: false,
                }
                .into(),
            };
            let result = match pending.client.invoke(&request).await {
                Err(grammers_mtsender::InvocationError::Rpc(err)) if err.code == 303 => {
                    let dc = err
                        .value
                        .and_then(|v| i32::try_from(v).ok())
                        .filter(|dc| *dc > 0)
                        .ok_or(TelegramError::Disconnected)?;
                    let old = pending
                        .store
                        .home_dc_id()
                        .map_err(|_| TelegramError::Disconnected)?;
                    handle.disconnect_from_dc(old);
                    pending
                        .store
                        .set_home_dc_id(dc)
                        .await
                        .map_err(|_| TelegramError::Disconnected)?;
                    pending.client.invoke(&request).await
                }
                other => other,
            };
            let tl::enums::auth::SentCode::Code(sent) =
                result.map_err(|e| map_invocation_error("start_login", e))?
            else {
                return Err(TelegramError::Internal(
                    "unsupported Telegram login response".into(),
                ));
            };
            use tl::enums::auth::SentCodeType as Kind;
            let hint = match sent.r#type {
                Kind::App(_) => "Telegram app".into(),
                Kind::Sms(_) => "SMS".into(),
                Kind::EmailCode(e)
                    if e.email_pattern.contains('*')
                        && e.email_pattern.len() < 255
                        && !e.email_pattern.chars().any(char::is_control) =>
                {
                    format!("email ({})", e.email_pattern)
                }
                Kind::EmailCode(_) => "email".into(),
                Kind::SetUpEmailRequired(_) => {
                    "email setup required in official Telegram client".into()
                }
                _ => "Telegram".into(),
            };
            pending.code_hash = sent.phone_code_hash;
            Ok((pending, hint))
        })?;
        self.pending_logins
            .lock()
            .map_err(|_| TelegramError::Internal("login state lock poisoned".into()))?
            .insert(challenge_id.clone(), pending);

        Ok(AuthChallenge {
            delivery_hint: Some(delivery_hint),
            challenge_id,
            requires_2fa: false,
        })
    }

    pub(super) fn phone_complete(
        &self,
        challenge: &AuthChallenge,
        code: &str,
        password_2fa: Option<&str>,
    ) -> Result<(SessionToken, AccountInfo), TelegramError> {
        let mut pending = self
            .pending_logins
            .lock()
            .map_err(|_| TelegramError::Internal("login state lock poisoned".into()))?
            .remove(&challenge.challenge_id)
            .ok_or(TelegramError::InvalidCode)?;

        let code = code.to_string();
        let pw = password_2fa.map(str::to_string);
        let outcome = self.runtime.block_on(async {
            if let Some(pw_tok) = pending.password_token.take() {
                let Some(password) = pw else {
                    pending.password_token = Some(pw_tok);
                    return Err((Some(pending), TelegramError::Password2faRequired));
                };
                match pending.client.check_password(pw_tok, password).await {
                    Ok(user) => Ok((pending, user)),
                    Err(SignInError::InvalidPassword(next_tok)) => {
                        pending.password_token = Some(next_tok);
                        Err((Some(pending), TelegramError::InvalidPassword))
                    }
                    Err(SignInError::Other(e)) => {
                        Err((None, map_invocation_error("complete_login", e)))
                    }
                    Err(_) => Err((None, TelegramError::InvalidPassword)),
                }
            } else {
                match sign_in(&pending, &code).await {
                    Ok(user) => Ok((pending, user)),
                    Err(SignInError::PasswordRequired(pw_tok)) => {
                        if let Some(password) = pw {
                            match pending.client.check_password(pw_tok, password).await {
                                Ok(user) => Ok((pending, user)),
                                Err(SignInError::InvalidPassword(next_tok)) => {
                                    pending.password_token = Some(next_tok);
                                    Err((Some(pending), TelegramError::InvalidPassword))
                                }
                                Err(SignInError::Other(e)) => {
                                    Err((None, map_invocation_error("complete_login", e)))
                                }
                                Err(_) => Err((None, TelegramError::InvalidPassword)),
                            }
                        } else {
                            pending.password_token = Some(pw_tok);
                            Err((Some(pending), TelegramError::Password2faRequired))
                        }
                    }
                    Err(SignInError::InvalidCode) => Err((None, TelegramError::InvalidCode)),
                    Err(SignInError::Other(e)) => {
                        Err((None, map_invocation_error("complete_login", e)))
                    }
                    Err(_) => Err((
                        None,
                        TelegramError::Internal("unsupported Telegram sign-in response".into()),
                    )),
                }
            }
        });

        match outcome {
            Ok((done, user)) => {
                let info = user_to_account_info(&user);
                let token = done.store.to_token()?;
                done.runner.abort();
                Ok((token, info))
            }
            Err((Some(keep), err)) => {
                self.pending_logins
                    .lock()
                    .map_err(|_| TelegramError::Internal("login state lock poisoned".into()))?
                    .insert(challenge.challenge_id.clone(), keep);
                Err(err)
            }
            Err((None, err)) => Err(err),
        }
    }
}

async fn sign_in(p: &PendingLogin, code: &str) -> Result<grammers_client::peer::User, SignInError> {
    use grammers_session::types::{PeerInfo as GPeer, UpdateState, UpdatesState};
    let req = tl::functions::auth::SignIn {
        phone_number: p.phone.clone(),
        phone_code_hash: p.code_hash.clone(),
        phone_code: Some(code.into()),
        email_verification: None,
    };
    match p.client.invoke(&req).await {
        Ok(tl::enums::auth::Authorization::Authorization(a)) => {
            let user = grammers_client::peer::User::from_raw(&p.client, a.user);
            let auth = user
                .to_ref()
                .await
                .map_err(|e| SignInError::Other(e.into()))?
                .map(|p| p.auth);
            p.store
                .cache_peer(GPeer::User {
                    id: user.id().bare_id_unchecked(),
                    auth,
                    is_self: Some(true),
                    bot: Some(user.is_bot()),
                })
                .await
                .map_err(|e| {
                    SignInError::Other(grammers_mtsender::InvocationError::Session(Box::new(e)))
                })?;
            if let Ok(tl::enums::updates::State::State(s)) =
                p.client.invoke(&tl::functions::updates::GetState {}).await
            {
                p.store
                    .set_update_state(UpdateState::All(UpdatesState {
                        pts: s.pts,
                        qts: s.qts,
                        date: s.date,
                        seq: s.seq,
                        channels: vec![],
                    }))
                    .await
                    .map_err(|e| {
                        SignInError::Other(grammers_mtsender::InvocationError::Session(Box::new(e)))
                    })?
            }
            Ok(user)
        }
        Ok(_) => Err(SignInError::SignUpRequired),
        Err(e) if e.is("SESSION_PASSWORD_NEEDED") => {
            let password = p
                .client
                .invoke(&tl::functions::account::GetPassword {})
                .await
                .map_err(SignInError::Other)?;
            Err(SignInError::PasswordRequired(PasswordToken::new(
                password.into(),
            )))
        }
        Err(e) if e.is("PHONE_CODE_*") => Err(SignInError::InvalidCode),
        Err(e) => Err(SignInError::Other(e)),
    }
}
