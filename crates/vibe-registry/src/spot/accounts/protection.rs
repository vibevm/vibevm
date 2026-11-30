//! Keyring enrollment and protected local session persistence.
use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::fs;
impl std::fmt::Debug for AccountManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccountManager")
            .field("keyring", &self.keyring.backend_name())
            .finish_non_exhaustive()
    }
}
impl AccountManager {
    pub fn for_transport(settings: &Path, t: &dyn TelegramTransport) -> Self {
        let m = Self::from_settings_dir(settings);
        match t.account_keyring(settings) {
            Some(k) => m.with_keyring(k),
            None => m,
        }
    }
    pub fn probe_keyring(&self) -> Result<(), SpotAccountError> {
        self.keyring.probe()
    }
    pub fn with_keyring(mut self, k: Arc<dyn OsKeyringStore>) -> Self {
        self.keyring = k;
        self
    }
    pub fn with_file_only(mut self) -> Self {
        self.file_only = true;
        self
    }
    pub fn with_file_fallback_consent(mut self, consent: fn() -> bool) -> Self {
        self.fallback_consent = Some(consent);
        self
    }
    pub fn with_allow_file_fallback(mut self, allow: bool) -> Self {
        self.allow_file_fallback = allow;
        self
    }
    pub(super) fn enroll_session(
        &self,
        id: &str,
        session: &SessionToken,
    ) -> Result<AccountProtection, SpotAccountError> {
        if self.file_only {
            self.layout.write_session(id, session)?;
            return Ok(AccountProtection::FileOnly);
        }
        let key = keyring::random::<32>()?;
        let name = format!("account-key:{id}");
        let sealed = seal_with_account_key(
            &key,
            format!("vibe-tg-session-v1:{id}").as_bytes(),
            session.0.as_bytes(),
        )?;
        match self.keyring.set_secret(&name, &STANDARD.encode(key)) {
            Ok(()) => {
                if let Err(e) =
                    store::write_private_atomic(&self.layout.session_path(id)?, sealed.as_bytes())
                {
                    self.keyring.delete_secret(&name)?;
                    return Err(e);
                }
                Ok(AccountProtection::OsKeyring)
            }
            Err(SpotAccountError::KeyringUnavailable(_))
                if self.allow_file_fallback
                    || self.fallback_consent.is_some_and(|confirm| confirm()) =>
            {
                self.layout.write_session(id, session)?;
                Ok(AccountProtection::FileOnly)
            }
            Err(e) => Err(e),
        }
    }
    pub(super) fn open_session(
        &self,
        p: &AccountProfile,
    ) -> Result<SessionToken, SpotAccountError> {
        let id = &p.account_id;
        let bytes = fs::read(self.layout.session_path(id)?).map_err(|_| {
            SpotAccountError::SessionMissing {
                account: id.clone(),
            }
        })?;
        let corrupt =
            || SpotAccountError::CorruptState("invalid or unauthenticated Telegram session".into());
        if bytes.starts_with(keyring::PREFIX.as_bytes()) {
            let key = keyring::master(self.keyring.as_ref(), id)?;
            let text = std::str::from_utf8(&bytes).map_err(|_| corrupt())?;
            let raw =
                unseal_with_account_key(&key, format!("vibe-tg-session-v1:{id}").as_bytes(), text)?;
            return String::from_utf8(raw)
                .map(SessionToken)
                .map_err(|_| corrupt());
        }
        if p.protection == AccountProtection::OsKeyring {
            return Err(corrupt());
        }
        serde_json::from_slice(&bytes).or_else(|_| {
            std::str::from_utf8(&bytes)
                .ok()
                .filter(|s| s.starts_with("vibe-grammers-v1:"))
                .map(|s| SessionToken(s.into()))
                .ok_or_else(corrupt)
        })
    }
    /// Resolve a bearer to exactly one enrolled profile under the same lock as PIN updates.
    pub(crate) fn session_policy(
        &self,
        session: &SessionToken,
    ) -> Result<(String, String, bool), SpotAccountError> {
        let invalid =
            || SpotAccountError::CorruptState("unverified Telegram account binding".into());
        let _lock = self.layout.lock_private()?;
        let mut found = None;
        for profile in self.layout.read_manifest()?.accounts {
            if self.open_session(&profile)? == *session {
                if found.is_some() {
                    return Err(invalid());
                }
                found = Some((profile.account_id, profile.alias, profile.write_pin_enabled));
            }
        }
        found.ok_or_else(invalid)
    }
    pub fn set_write_pin(&self, account: &str, pin: &str) -> Result<(), SpotAccountError> {
        let v = keyring::pin_value(pin)?;
        self.update_pin(account, Some(v))
    }
    pub fn clear_write_pin(&self, account: &str) -> Result<(), SpotAccountError> {
        self.update_pin(account, None)
    }
    fn update_pin(&self, account: &str, value: Option<String>) -> Result<(), SpotAccountError> {
        let _lock = self.layout.lock_private()?;
        let mut m = self.layout.read_manifest()?;
        let default = m.default_account_id.as_deref();
        let p = m
            .accounts
            .iter_mut()
            .find(|p| {
                if account == "default" {
                    Some(&p.account_id[..]) == default
                } else {
                    p.alias == account || p.account_id == account
                }
            })
            .ok_or_else(|| SpotAccountError::AccountNotFound {
                alias: account.into(),
            })?;
        let k = format!("write-pin:{}", p.account_id);
        let old = self.keyring.get_secret(&k)?;
        if let Some(v) = &value {
            self.keyring.set_secret(&k, v)?
        } else {
            self.keyring.delete_secret(&k)?
        }
        p.write_pin_enabled = value.is_some();
        if let Err(e) = self.layout.write_manifest(&m) {
            if let Some(old) = old {
                self.keyring.set_secret(&k, &old)?
            } else {
                self.keyring.delete_secret(&k)?;
            }
            return Err(e);
        }
        Ok(())
    }
    pub fn has_write_pin(&self, account: &str) -> Result<bool, SpotAccountError> {
        let _lock = self.layout.lock_private()?;
        let m = self.layout.read_manifest()?;
        let idx = find_account_index(&m, account)?;
        Ok(m.accounts[idx].write_pin_enabled)
    }
    pub fn verify_write_pin(&self, id: &str, pin: &str) -> Result<bool, SpotAccountError> {
        store::validate_id_component(id, "account_id")?;
        let Some(value) = self.keyring.get_secret(&format!("write-pin:{id}"))? else {
            return Ok(false);
        };
        keyring::verify_pin(&value, pin)
    }
    pub(super) fn remove_protection(&self, p: &AccountProfile) -> Result<(), SpotAccountError> {
        if p.write_pin_enabled {
            self.keyring
                .delete_secret(&format!("write-pin:{}", p.account_id))?;
        }
        if p.protection == AccountProtection::OsKeyring {
            self.keyring
                .delete_secret(&format!("account-key:{}", p.account_id))?;
        }
        match fs::remove_file(self.layout.peer_cache_path(&p.account_id)?) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(SpotAccountError::Storage(
                "failed to remove account peer cache".into(),
            )),
        }
    }
}

impl AccountManager {
    pub(crate) fn load_peer_metadata(
        &self,
        id: &str,
    ) -> Result<crate::spot::transport::PersistentPeerCache, SpotAccountError> {
        let _lock = self.layout.lock_private()?;
        let manifest = self.layout.read_manifest()?;
        let profile = manifest
            .accounts
            .iter()
            .find(|p| p.account_id == id)
            .ok_or_else(|| SpotAccountError::AccountNotFound { alias: id.into() })?;
        let data = match fs::read(self.layout.peer_cache_path(id)?) {
            Ok(d) => d,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Default::default()),
            Err(_) => {
                return Err(SpotAccountError::Storage(
                    "cannot read private peer cache".into(),
                ));
            }
        };
        let bad = || SpotAccountError::CorruptState("invalid private peer cache".into());
        let raw = match profile.protection {
            AccountProtection::FileOnly => data,
            AccountProtection::OsKeyring => unseal_with_account_key(
                &keyring::master(self.keyring.as_ref(), id)?,
                format!("vibe-tg-peercache-v1:{id}").as_bytes(),
                std::str::from_utf8(&data).map_err(|_| bad())?,
            )?,
        };
        let cache: crate::spot::transport::PersistentPeerCache =
            serde_json::from_slice(&raw).map_err(|_| bad())?;
        if cache.schema != 1 {
            return Err(bad());
        }
        Ok(cache)
    }
    pub(crate) fn save_peer_metadata(
        &self,
        id: &str,
        cache: &crate::spot::transport::PersistentPeerCache,
    ) -> Result<(), SpotAccountError> {
        let _lock = self.layout.lock_private()?;
        let manifest = self.layout.read_manifest()?;
        let p = manifest
            .accounts
            .iter()
            .find(|p| p.account_id == id)
            .ok_or_else(|| SpotAccountError::AccountNotFound { alias: id.into() })?;
        let raw = serde_json::to_vec(cache)
            .map_err(|_| SpotAccountError::Storage("cannot encode peer cache".into()))?;
        let bytes = match p.protection {
            AccountProtection::OsKeyring => seal_with_account_key(
                &keyring::master(self.keyring.as_ref(), id)?,
                format!("vibe-tg-peercache-v1:{id}").as_bytes(),
                &raw,
            )?
            .into_bytes(),
            AccountProtection::FileOnly => raw,
        };
        store::write_private_atomic(&self.layout.peer_cache_path(id)?, &bytes)
    }
}
