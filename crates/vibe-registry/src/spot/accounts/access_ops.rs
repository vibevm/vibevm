//! Access-file export/import, registry explicit-reference inspection, and
//! interactive/non-interactive login onboarding helpers (`PROP-086#SPOT-ACCESS`,
//! `PROP-088#TG-DEFAULT`).
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ACCESS");

use std::path::Path;

use vibe_core::manifest::{RegistrySection, RegistryType};
use vibe_core::spot::{SpotAccessFile, SpotSecret};

use crate::spot::transport::TelegramTransport;

use super::store::{generate_random_id, generate_secret_key_b64};
use super::{
    AccountManager, ImportedAccess, LoginPrompt, PinnedAccount, SpotAccountError, StoredKeyRecord,
};

/// Return the names of all Spot `[[registry]]` entries that explicitly pin `alias`
/// (entries with `account = None` or `account = "default"` follow the portable default
/// and are intentionally excluded).
pub fn find_explicit_registry_refs(alias: &str, registries: &[RegistrySection]) -> Vec<String> {
    if alias == "default" {
        return Vec::new();
    }
    registries
        .iter()
        .filter(|reg| reg.r#type == Some(RegistryType::Spot))
        .filter(|reg| {
            reg.spot
                .as_ref()
                .and_then(|s| s.account.as_deref())
                .is_some_and(|acc| acc == alias)
        })
        .map(|reg| reg.name.clone())
        .collect()
}

/// Format an actionable secret-free login hint for non-interactive callers.
pub fn format_login_instructions(requested_account: Option<&str>) -> String {
    match requested_account {
        Some(alias) if alias != "default" => format!(
            "Telegram account `{alias}` is not logged in; run `vibe tg login --name {alias}` interactively first"
        ),
        _ => "no Telegram account is logged in; run `vibe tg login` interactively first".into(),
    }
}

impl AccountManager {
    /// Generate a fresh 32-byte Spot repository key and persist it under `private/keys/`.
    pub fn create_repo_key(
        &self,
        repo_id: &str,
        invite: Option<SpotSecret>,
    ) -> Result<StoredKeyRecord, SpotAccountError> {
        let key_ref = generate_random_id("spotkey")?;
        let record = StoredKeyRecord {
            key_ref,
            repo_id: repo_id.to_string(),
            key_b64: generate_secret_key_b64()?,
            invite,
        };
        self.layout().write_key_record(&record)?;
        Ok(record)
    }

    /// Persist a known 32-byte Spot repository key under `private/keys/`.
    pub fn store_repo_key(
        &self,
        repo_id: &str,
        key_b64: SpotSecret,
        invite: Option<SpotSecret>,
    ) -> Result<StoredKeyRecord, SpotAccountError> {
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        let decoded = STANDARD
            .decode(&key_b64.0)
            .map_err(|_| SpotAccountError::InvalidAccessFile("invalid base64 key".into()))?;
        if decoded.len() != 32 {
            return Err(SpotAccountError::InvalidAccessFile(
                "Spot key must be exactly 32 bytes".into(),
            ));
        }
        let key_ref = generate_random_id("spotkey")?;
        let record = StoredKeyRecord {
            key_ref,
            repo_id: repo_id.to_string(),
            key_b64,
            invite,
        };
        self.layout().write_key_record(&record)?;
        Ok(record)
    }

    pub fn load_repo_key(&self, key_ref: &str) -> Result<StoredKeyRecord, SpotAccountError> {
        self.layout().read_key_record(key_ref)
    }

    /// Explicitly export a validated `SpotAccessFile` to a `0o600` file atomically.
    /// Never includes Telegram sessions, phone numbers, or publisher lists.
    pub fn export_access_file(
        &self,
        access: &SpotAccessFile,
        dest: &Path,
    ) -> Result<(), SpotAccountError> {
        access
            .validate()
            .map_err(|e| SpotAccountError::InvalidAccessFile(e.to_string()))?;
        access
            .write_private_file(dest)
            .map_err(|e| SpotAccountError::Storage(e.to_string()))
    }

    /// Validate an access file BEFORE writing any local state; then store the key and
    /// private invite under `private/keys/` and return a secret-free `RegistrySection`
    /// using `spot://telegram/<repo_id>` and `key_ref`.
    pub fn import_access_file(
        &self,
        path: &Path,
        alias: &str,
    ) -> Result<ImportedAccess, SpotAccountError> {
        let access = crate::spot::access_source::read_local(path)?;
        self.import_access_file_data(&access, alias)
    }
    /// Persist the very same access document that passed peer and head checks.
    pub fn import_access_file_data(
        &self,
        access: &SpotAccessFile,
        alias: &str,
    ) -> Result<ImportedAccess, SpotAccountError> {
        let mut access = access.clone();
        for endpoint in std::iter::once(&mut access.registry).chain(access.data.iter_mut()) {
            if let Some(raw) = endpoint.url.as_deref()
                && raw.starts_with("spot-telegram-")
            {
                endpoint.url =
                    Some(crate::spot::normalize_social_spot_url(raw).ok_or_else(|| {
                        SpotAccountError::InvalidAccessFile("invalid Telegram endpoint".into())
                    })?);
            }
            if let Some(url) = endpoint.url.as_deref()
                && let Ok(crate::spot::peers::TelegramTarget::PrivateInviteHash(h)) =
                    crate::spot::peers::parse_telegram_target(url)
                && access.invite.is_none()
            {
                access.invite = Some(SpotSecret(format!("https://t.me/+{h}")));
            }
        }
        access
            .validate()
            .map_err(|_| SpotAccountError::InvalidAccessFile("invalid access document".into()))?;
        let key_record = self.store_repo_key(
            &access.repo_id,
            access.key_b64.clone(),
            access.invite.clone(),
        )?;
        let locator_ref = crate::spot::spot_telegram_locator(&access.repo_id);
        let registry_entry = access.to_registry_entry(alias, &key_record.key_ref, &locator_ref);
        Ok(ImportedAccess {
            repo_id: access.repo_id,
            key_ref: key_record.key_ref,
            locator_ref,
            registry_entry,
        })
    }

    /// Resolve the requested Telegram account, or — if interactive and missing — prompt
    /// the user to log in and immediately continue the operation (`PROP-088#TG-DEFAULT`).
    ///
    /// Never substitutes a different account when an explicit alias is missing, and never
    /// prompts in non-interactive mode.
    pub fn ensure_account_or_login(
        &self,
        requested: Option<&str>,
        interactive: bool,
        prompt: &mut dyn LoginPrompt,
        transport: &dyn TelegramTransport,
    ) -> Result<PinnedAccount, SpotAccountError> {
        match self.resolve_account_for_op(requested) {
            Ok(pinned) => {
                transport.bind_account_session(&pinned.session, &pinned.account_id)?;
                Ok(pinned)
            }
            Err(SpotAccountError::LoginRequired { .. }) => {
                if !interactive {
                    return Err(SpotAccountError::LoginRequired {
                        hint: format_login_instructions(requested),
                    });
                }
                let target_alias = requested.filter(|a| *a != "default");
                self.login_interactive(target_alias, prompt, transport)
            }
            Err(SpotAccountError::AccountNotFound { ref alias }) => {
                if !interactive {
                    return Err(SpotAccountError::LoginRequired {
                        hint: format_login_instructions(Some(alias)),
                    });
                }
                self.login_interactive(Some(alias), prompt, transport)
            }
            Err(other) => Err(other),
        }
    }
}
