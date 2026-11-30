//! Live QR authorization. The runner is aborted on every terminal path, including errors.
use super::*;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use grammers_session::Session;
pub(super) struct Pending {
    store: Arc<GrammersSessionStore>,
    client: Client,
    runner: JoinHandle<()>,
    password: Option<PasswordToken>,
}
impl Drop for Pending {
    fn drop(&mut self) {
        self.runner.abort();
    }
}
impl Pending {
    async fn step(&mut self, api: &GrammersApiConfig) -> Result<QrLoginState, TelegramError> {
        use tl::enums::auth::LoginToken as Token;
        let mut result = self
            .client
            .invoke(&tl::functions::auth::ExportLoginToken {
                api_id: api.api_id,
                api_hash: api.api_hash.clone(),
                except_ids: vec![],
            })
            .await;
        for _ in 0..4 {
            match result {
                Ok(Token::Token(t)) => {
                    return Ok(QrLoginState::Waiting(QrLoginToken {
                        token_b64url: URL_SAFE_NO_PAD.encode(t.token),
                        expires_unix: i64::from(t.expires),
                    }));
                }
                Ok(Token::MigrateTo(m)) => {
                    self.store
                        .set_home_dc_id(m.dc_id)
                        .await
                        .map_err(|_| TelegramError::Disconnected)?;
                    result = self
                        .client
                        .invoke_in_dc(
                            m.dc_id,
                            &tl::functions::auth::ImportLoginToken { token: m.token },
                        )
                        .await;
                }
                Ok(Token::Success(_)) => {
                    let user = self
                        .client
                        .get_me()
                        .await
                        .map_err(|e| map_invocation_error("QR authorization", e))?;
                    return Ok(QrLoginState::Authorized {
                        session: self.store.to_token()?,
                        info: user_to_account_info(&user),
                    });
                }
                Err(e) if e.is("SESSION_PASSWORD_NEEDED") => {
                    let pw = self
                        .client
                        .invoke(&tl::functions::account::GetPassword {})
                        .await
                        .map_err(|e| map_invocation_error("QR password challenge", e))?;
                    self.password = Some(PasswordToken::new(pw.into()));
                    return Ok(QrLoginState::Password2faRequired);
                }
                Err(e) => return Err(map_invocation_error("QR authorization", e)),
            }
        }
        Err(TelegramError::Internal("QR migration limit reached".into()))
    }
}
impl GrammersTransport {
    fn retain_qr(&self, id: &QrLoginChallengeId, p: Pending) -> Result<(), TelegramError> {
        self.pending_qr
            .lock()
            .map_err(|_| TelegramError::Disconnected)?
            .insert(id.clone(), p);
        Ok(())
    }
    fn take_qr(&self, id: &QrLoginChallengeId) -> Result<Pending, TelegramError> {
        self.pending_qr
            .lock()
            .map_err(|_| TelegramError::Disconnected)?
            .remove(id)
            .ok_or(TelegramError::InvalidCode)
    }
    fn advance(
        &self,
        id: &QrLoginChallengeId,
        mut p: Pending,
    ) -> Result<QrLoginState, TelegramError> {
        let state = self.runtime.block_on(p.step(&self.api))?;
        if !matches!(state, QrLoginState::Authorized { .. }) {
            self.retain_qr(id, p)?;
        }
        Ok(state)
    }
    pub(super) fn qr_start(&self) -> Result<(QrLoginChallengeId, QrLoginState), TelegramError> {
        let id = QrLoginChallengeId(random_challenge_id()?.0);
        let p = self.runtime.block_on(async {
            let store = Arc::new(GrammersSessionStore::default());
            let pool = SenderPool::new(store.clone(), self.api.api_id);
            let client = Client::new(pool.handle);
            let runner = tokio::spawn(async move {
                let _ = pool.runner.run().await;
            });
            Pending {
                store,
                client,
                runner,
                password: None,
            }
        });
        let state = self.advance(&id, p)?;
        Ok((id, state))
    }
    pub(super) fn qr_poll(&self, id: &QrLoginChallengeId) -> Result<QrLoginState, TelegramError> {
        self.advance(id, self.take_qr(id)?)
    }
    pub(super) fn qr_password(
        &self,
        id: &QrLoginChallengeId,
        pw: &str,
    ) -> Result<(SessionToken, AccountInfo), TelegramError> {
        let mut p = self.take_qr(id)?;
        let token = p.password.take().ok_or(TelegramError::InvalidCode)?;
        match self.runtime.block_on(p.client.check_password(token, pw)) {
            Ok(user) => Ok((p.store.to_token()?, user_to_account_info(&user))),
            Err(SignInError::InvalidPassword(next)) => {
                p.password = Some(next);
                self.retain_qr(id, p)?;
                Err(TelegramError::InvalidPassword)
            }
            Err(SignInError::Other(e)) => Err(map_invocation_error("QR password", e)),
            Err(_) => Err(TelegramError::SessionRevoked),
        }
    }
}
