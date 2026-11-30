//! Live phone and password challenges.
use super::*;
impl GrammersTransport {
    pub(super) fn phone_start(&self, phone: &str) -> Result<AuthChallenge, TelegramError> {
        let store = Arc::new(GrammersSessionStore::default());
        let api_id = self.api.api_id;
        let api_hash = self.api.api_hash.clone();
        let phone = phone.to_string();
        let challenge_id = random_challenge_id()?;

        let pending = self.runtime.block_on(async move {
            let pool = SenderPool::new(Arc::clone(&store), api_id);
            let client = Client::new(pool.handle);
            let runner = tokio::spawn(async move {
                let _ = pool.runner.run().await;
            });
            let login_token = match client.request_login_code(&phone, &api_hash).await {
                Ok(tok) => tok,
                Err(err) => {
                    runner.abort();
                    return Err(map_invocation_error("start_login", err));
                }
            };
            Ok(PendingLogin {
                store,
                client,
                runner,
                login_token,
                password_token: None,
            })
        })?;

        self.pending_logins
            .lock()
            .map_err(|_| TelegramError::Internal("login state lock poisoned".into()))?
            .insert(challenge_id.clone(), pending);

        Ok(AuthChallenge {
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
                match pending.client.sign_in(&pending.login_token, &code).await {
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
                    Err(other) => Err((None, TelegramError::Internal(other.to_string()))),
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
