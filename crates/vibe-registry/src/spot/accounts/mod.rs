//! Multi-account Telegram user session management, atomic portable `default`,
//! local vs server-revoked logout, and isolated private/cache storage
//! (`PROP-088#TG-ACCOUNT`, `PROP-088#TG-DEFAULT`, `PROP-088#TG-CACHE`).

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-ACCOUNT");

mod access_ops;
mod keyring;
mod protection;
mod qr;
pub use keyring::*;
use std::sync::Arc;
mod store;
#[cfg(not(windows))]
pub(crate) use store::write_private_atomic;
mod types;

pub use access_ops::{find_explicit_registry_refs, format_login_instructions};
pub use store::{DEFAULT_MAX_CACHE_BYTES, SpotStorageLayout};
pub use types::*;

use std::path::Path;

use vibe_core::manifest::RegistrySection;

use crate::spot::transport::{AccountInfo, PeerId, SessionToken, TelegramError, TelegramTransport};

use store::{AccountsManifest, generate_random_id, validate_alias};

/// Coordinator for multi-account Telegram profiles, keys, and disposable history cache.
#[derive(Clone)]
pub struct AccountManager {
    layout: SpotStorageLayout,
    keyring: Arc<dyn OsKeyringStore>,
    allow_file_fallback: bool,
    file_only: bool,
    fallback_consent: Option<fn() -> bool>,
}

impl AccountManager {
    pub fn from_settings_dir(settings_dir: impl AsRef<Path>) -> Self {
        Self::with_layout(SpotStorageLayout::from_settings_dir(settings_dir))
    }

    pub fn with_layout(layout: SpotStorageLayout) -> Self {
        Self {
            layout,
            keyring: Arc::new(SystemOsKeyring),
            allow_file_fallback: false,
            file_only: false,
            fallback_consent: None,
        }
    }

    pub fn layout(&self) -> &SpotStorageLayout {
        &self.layout
    }

    /// Run full user login (phone + code + optional 2FA) against `transport`.
    /// Any error, cancellation, expired code, or revoked session creates zero local profile.
    pub fn login_interactive(
        &self,
        requested_alias: Option<&str>,
        prompt: &mut dyn LoginPrompt,
        transport: &dyn TelegramTransport,
    ) -> Result<PinnedAccount, SpotAccountError> {
        if let Some(alias) = requested_alias {
            validate_alias(alias)?;
        }
        let Some(phone) = prompt.prompt_phone()? else {
            return Err(SpotAccountError::Cancelled);
        };
        if phone.trim().is_empty() {
            return Err(SpotAccountError::Cancelled);
        }
        let challenge = transport.start_login(phone.trim())?;
        if let Some(hint) = challenge.delivery_hint.as_deref() {
            prompt.code_delivery(hint);
        }
        let Some(code) = prompt.prompt_code()? else {
            return Err(SpotAccountError::Cancelled);
        };
        if code.trim().is_empty() {
            return Err(SpotAccountError::Cancelled);
        }
        let password = if challenge.requires_2fa {
            let Some(pw) = prompt.prompt_2fa_password()? else {
                return Err(SpotAccountError::Cancelled);
            };
            if pw.is_empty() {
                return Err(SpotAccountError::Cancelled);
            }
            Some(pw)
        } else {
            None
        };
        let (session, info) =
            match transport.complete_login(&challenge, code.trim(), password.as_deref()) {
                Err(TelegramError::Password2faRequired) if password.is_none() => {
                    let pw = prompt
                        .prompt_2fa_password()?
                        .filter(|p| !p.is_empty())
                        .ok_or(SpotAccountError::Cancelled)?;
                    transport.complete_login(&challenge, code.trim(), Some(&pw))?
                }
                other => other?,
            };
        // Verify session is active before persisting anything locally.
        let verified = transport.check_session(&session)?;
        self.register_logged_in_account(requested_alias, session, verified.max_display(info))
    }

    /// Persist a freshly authenticated session under lock.
    fn register_logged_in_account(
        &self,
        requested_alias: Option<&str>,
        session: SessionToken,
        info: AccountInfo,
    ) -> Result<PinnedAccount, SpotAccountError> {
        let _lock = self.layout.lock_private()?;
        let mut manifest = self.layout.read_manifest()?;
        let is_first = manifest.accounts.is_empty();
        let alias = match requested_alias {
            Some("default") if !is_first => return Err(SpotAccountError::ReservedDefaultAlias),
            Some(explicit) => {
                validate_alias(explicit)?;
                if manifest.accounts.iter().any(|a| a.alias == explicit) {
                    return Err(SpotAccountError::AliasAlreadyExists {
                        alias: explicit.to_string(),
                    });
                }
                explicit.to_string()
            }
            None if let Some(alias) = username_alias(info.username.as_deref(), &manifest) => alias,
            None if is_first => "default".to_string(),
            None => next_auto_alias(&manifest),
        };
        let account_id = generate_random_id("acct")?;
        let protection = self.enroll_session(&account_id, &session)?;
        let profile = AccountProfile {
            username: info.username.clone(),
            protection,
            write_pin_enabled: false,
            account_id: account_id.clone(),
            alias: alias.clone(),
            user_id: info.user_id.clone(),
            display_name: info.display_name.clone(),
        };
        manifest.accounts.push(profile);
        if is_first || manifest.default_account_id.is_none() {
            manifest.default_account_id = Some(account_id.clone());
        }
        if let Err(err) = self.layout.write_manifest(&manifest) {
            let _ = self.layout.delete_session(&account_id);
            if protection == AccountProtection::OsKeyring {
                let _ = self
                    .keyring
                    .delete_secret(&format!("account-key:{account_id}"));
            }
            return Err(err);
        }
        Ok(PinnedAccount {
            username: info.username,
            account_id,
            alias,
            user_id: info.user_id,
            display_name: info.display_name,
            session,
        })
    }

    /// List all local accounts with default flag, session presence, and cache usage.
    pub fn list_accounts(&self) -> Result<Vec<AccountSummary>, SpotAccountError> {
        let _lock = self.layout.lock_private()?;
        let manifest = self.layout.read_manifest()?;
        let mut out = Vec::with_capacity(manifest.accounts.len());
        for acct in &manifest.accounts {
            let session_present = self.layout.session_path(&acct.account_id)?.is_file();
            let cache_bytes = self.layout.account_cache_bytes(&acct.account_id)?;
            out.push(AccountSummary {
                username: acct.username.clone(),
                protection: acct.protection,
                write_pin_enabled: acct.write_pin_enabled,
                account_id: acct.account_id.clone(),
                alias: acct.alias.clone(),
                is_default: manifest.default_account_id.as_deref()
                    == Some(acct.account_id.as_str()),
                user_id: acct.user_id.clone(),
                display_name: acct.display_name.clone(),
                session_present,
                cache_bytes,
            });
        }
        Ok(out)
    }

    /// Resolve and pin the account for one operation (`None` or `Some("default")` follow
    /// the current portable `default`; an explicit alias stays pinned and is never substituted).
    pub fn resolve_account_for_op(
        &self,
        requested: Option<&str>,
    ) -> Result<PinnedAccount, SpotAccountError> {
        let _lock = self.layout.lock_private()?;
        let manifest = self.layout.read_manifest()?;
        let profile = match requested {
            None | Some("default") => {
                let default_id = manifest.default_account_id.as_deref().ok_or_else(|| {
                    SpotAccountError::LoginRequired {
                        hint: format_login_instructions(requested),
                    }
                })?;
                manifest
                    .accounts
                    .iter()
                    .find(|a| a.account_id == default_id)
                    .ok_or_else(|| SpotAccountError::LoginRequired {
                        hint: format_login_instructions(requested),
                    })?
            }
            Some(explicit) => manifest
                .accounts
                .iter()
                .find(|a| a.alias == explicit || a.account_id == explicit)
                .ok_or_else(|| SpotAccountError::AccountNotFound {
                    alias: explicit.to_string(),
                })?,
        };
        let session = self.open_session(profile)?;
        Ok(PinnedAccount {
            username: profile.username.clone(),
            account_id: profile.account_id.clone(),
            alias: profile.alias.clone(),
            user_id: profile.user_id.clone(),
            display_name: profile.display_name.clone(),
            session,
        })
    }

    /// Atomically move the portable `default` pointer to `target` without moving any
    /// session files, cache directories, or rewriting `registry.toml`.
    pub fn set_default(&self, target: &str) -> Result<AccountProfile, SpotAccountError> {
        let _lock = self.layout.lock_private()?;
        let mut manifest = self.layout.read_manifest()?;
        let target_idx = find_account_index(&manifest, target)?;
        let target_id = manifest.accounts[target_idx].account_id.clone();
        // If another account still carried the initial auto-assigned `"default"` alias,
        // give it a stable non-default alias so `"default"` remains uniquely portable.
        let prev_default_alias_idx = manifest
            .accounts
            .iter()
            .position(|a| a.alias == "default" && a.account_id != target_id);
        if let Some(prev_idx) = prev_default_alias_idx {
            let fallback = next_auto_alias(&manifest);
            manifest.accounts[prev_idx].alias = fallback;
        }
        manifest.default_account_id = Some(target_id);
        let chosen = manifest.accounts[target_idx].clone();
        self.layout.write_manifest(&manifest)?;
        Ok(chosen)
    }

    /// Rename one account's alias and report any affected explicit `[[registry]]` references
    /// without silently rewriting `registry.toml`.
    pub fn rename_account(
        &self,
        target: &str,
        new_alias: &str,
        registries: &[RegistrySection],
    ) -> Result<RenameReport, SpotAccountError> {
        validate_alias(new_alias)?;
        if new_alias == "default" {
            return Err(SpotAccountError::ReservedDefaultAlias);
        }
        let _lock = self.layout.lock_private()?;
        let mut manifest = self.layout.read_manifest()?;
        let idx = find_account_index(&manifest, target)?;
        if manifest
            .accounts
            .iter()
            .enumerate()
            .any(|(i, a)| i != idx && a.alias == new_alias)
        {
            return Err(SpotAccountError::AliasAlreadyExists {
                alias: new_alias.to_string(),
            });
        }
        let old_alias = manifest.accounts[idx].alias.clone();
        let account_id = manifest.accounts[idx].account_id.clone();
        manifest.accounts[idx].alias = new_alias.to_string();
        self.layout.write_manifest(&manifest)?;
        self.layout.write_manifest(&manifest)?;
        let affected_registries = find_explicit_registry_refs(&old_alias, registries);
        Ok(RenameReport {
            username: manifest.accounts[idx].username.clone(),
            display_name: manifest.accounts[idx].display_name.clone(),
            account_id,
            old_alias,
            new_alias: new_alias.to_string(),
            affected_registries,
        })
    }

    /// Check live status of an account on the server (or report `Offline` without calls).
    pub fn check_live_status(
        &self,
        requested: Option<&str>,
        offline: bool,
        transport: &dyn TelegramTransport,
    ) -> Result<(PinnedAccount, LiveSessionState), SpotAccountError> {
        let pinned = self.resolve_account_for_op(requested)?;
        if offline {
            return Ok((pinned, LiveSessionState::Offline));
        }
        transport.bind_account_session(&pinned.session, &pinned.account_id)?;
        let state = match transport.check_session(&pinned.session) {
            Ok(info) => LiveSessionState::Active(info),
            Err(TelegramError::SessionRevoked) => LiveSessionState::Revoked,
            Err(TelegramError::Offline) => LiveSessionState::Offline,
            Err(other) => LiveSessionState::Unreachable(other.to_string()),
        };
        Ok((pinned, state))
    }

    /// Revoke the Telegram session on the server AND remove local profile/session/cache.
    /// Never claims server revocation when offline or when server revocation fails.
    pub fn logout_revoke(
        &self,
        target: &str,
        new_default: Option<&str>,
        registries: &[RegistrySection],
        offline: bool,
        transport: &dyn TelegramTransport,
    ) -> Result<LogoutReport, SpotAccountError> {
        if offline {
            return Err(SpotAccountError::CannotRevokeOffline);
        }
        // Pre-validate target and default-reassignment requirements BEFORE revoking on server.
        let (account_id, session) = {
            let _lock = self.layout.lock_private()?;
            let manifest = self.layout.read_manifest()?;
            let idx = find_account_index(&manifest, target)?;
            let acct = &manifest.accounts[idx];
            validate_removal_default_plan(&manifest, &acct.account_id, new_default)?;
            let session = self.open_session(acct)?;
            (acct.account_id.clone(), session)
        };
        match transport.revoke_session(&session) {
            Ok(()) | Err(TelegramError::SessionRevoked) => {}
            Err(TelegramError::Offline) => return Err(SpotAccountError::CannotRevokeOffline),
            Err(other) => return Err(SpotAccountError::Transport(other)),
        }
        self.remove_local_locked(&account_id, new_default, registries, true)
    }

    /// Remove local profile, session, and history cache WITHOUT contacting Telegram.
    /// Reports `revoked_on_server = false` so callers never falsely claim server revocation.
    pub fn forget_local(
        &self,
        target: &str,
        new_default: Option<&str>,
        registries: &[RegistrySection],
    ) -> Result<LogoutReport, SpotAccountError> {
        let account_id = {
            let _lock = self.layout.lock_private()?;
            let manifest = self.layout.read_manifest()?;
            let idx = find_account_index(&manifest, target)?;
            manifest.accounts[idx].account_id.clone()
        };
        self.remove_local_locked(&account_id, new_default, registries, false)
    }

    fn remove_local_locked(
        &self,
        account_id: &str,
        new_default: Option<&str>,
        registries: &[RegistrySection],
        revoked_on_server: bool,
    ) -> Result<LogoutReport, SpotAccountError> {
        let _lock = self.layout.lock_private()?;
        let mut manifest = self.layout.read_manifest()?;
        let idx = manifest
            .accounts
            .iter()
            .position(|a| a.account_id == account_id)
            .ok_or_else(|| SpotAccountError::AccountNotFound {
                alias: account_id.to_string(),
            })?;
        let default_outcome = validate_removal_default_plan(&manifest, account_id, new_default)?;
        let removed = manifest.accounts.remove(idx);
        match &default_outcome {
            DeleteDefaultOutcome::Unchanged => {}
            DeleteDefaultOutcome::PromotedToSoleRemaining { account_id, .. }
            | DeleteDefaultOutcome::ReassignedToChosen { account_id, .. } => {
                manifest.default_account_id = Some(account_id.clone());
            }
            DeleteDefaultOutcome::NoAccountsRemaining => {
                manifest.default_account_id = None;
            }
        }
        self.remove_protection(&removed)?;
        self.layout.delete_session(&removed.account_id)?;
        let _ = self.layout.clear_account_cache(&removed.account_id)?;
        self.layout.write_manifest(&manifest)?;
        let affected_registries = find_explicit_registry_refs(&removed.alias, registries);
        Ok(LogoutReport {
            username: removed.username,
            display_name: removed.display_name,
            account_id: removed.account_id,
            alias: removed.alias,
            revoked_on_server,
            local_removed: true,
            default_outcome,
            affected_registries,
        })
    }

    pub fn clear_history_cache_for_peer(
        &self,
        account: Option<&str>,
        peer_id: &PeerId,
    ) -> Result<u64, SpotAccountError> {
        let pinned = self.resolve_account_for_op(account)?;
        self.layout.clear_peer_cache(&pinned.account_id, peer_id)
    }

    pub fn clear_history_cache_for_account(
        &self,
        account: Option<&str>,
    ) -> Result<u64, SpotAccountError> {
        let pinned = self.resolve_account_for_op(account)?;
        self.layout.clear_account_cache(&pinned.account_id)
    }

    pub fn clear_all_history_cache(&self) -> Result<u64, SpotAccountError> {
        self.layout.clear_all_cache()
    }
}

trait AccountInfoExt {
    fn max_display(self, fallback: AccountInfo) -> AccountInfo;
}

impl AccountInfoExt for AccountInfo {
    fn max_display(mut self, fallback: AccountInfo) -> AccountInfo {
        self.username = self.username.or(fallback.username);
        if self.display_name.is_empty() {
            self.display_name = fallback.display_name;
        }
        self
    }
}

fn find_account_index(
    manifest: &AccountsManifest,
    target: &str,
) -> Result<usize, SpotAccountError> {
    if target == "default" {
        let default_id = manifest.default_account_id.as_deref().ok_or_else(|| {
            SpotAccountError::AccountNotFound {
                alias: "default".into(),
            }
        })?;
        return manifest
            .accounts
            .iter()
            .position(|a| a.account_id == default_id)
            .ok_or_else(|| SpotAccountError::AccountNotFound {
                alias: "default".into(),
            });
    }
    manifest
        .accounts
        .iter()
        .position(|a| a.alias == target || a.account_id == target)
        .ok_or_else(|| SpotAccountError::AccountNotFound {
            alias: target.to_string(),
        })
}

fn validate_removal_default_plan(
    manifest: &AccountsManifest,
    removing_id: &str,
    new_default: Option<&str>,
) -> Result<DeleteDefaultOutcome, SpotAccountError> {
    let removing_default = manifest.default_account_id.as_deref() == Some(removing_id);
    if !removing_default {
        return Ok(DeleteDefaultOutcome::Unchanged);
    }
    let remaining: Vec<&AccountProfile> = manifest
        .accounts
        .iter()
        .filter(|a| a.account_id != removing_id)
        .collect();
    match remaining.as_slice() {
        [] => Ok(DeleteDefaultOutcome::NoAccountsRemaining),
        [sole] => Ok(DeleteDefaultOutcome::PromotedToSoleRemaining {
            account_id: sole.account_id.clone(),
            alias: sole.alias.clone(),
        }),
        many => match new_default {
            Some(choice) => {
                let picked = many
                    .iter()
                    .find(|a| a.alias == choice || a.account_id == choice)
                    .ok_or_else(|| SpotAccountError::AccountNotFound {
                        alias: choice.to_string(),
                    })?;
                Ok(DeleteDefaultOutcome::ReassignedToChosen {
                    account_id: picked.account_id.clone(),
                    alias: picked.alias.clone(),
                })
            }
            None => Err(SpotAccountError::DefaultSelectionRequired {
                candidates: many.iter().map(|a| a.alias.clone()).collect(),
            }),
        },
    }
}

fn username_alias(username: Option<&str>, manifest: &AccountsManifest) -> Option<String> {
    let base: String = username?
        .trim_start_matches('@')
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .collect();
    if base == "default" || validate_alias(&base).is_err() {
        return None;
    }
    if !manifest.accounts.iter().any(|a| a.alias == base) {
        return Some(base);
    }
    for n in 2..=manifest.accounts.len() + 1 {
        let suffix = format!("-{n}");
        let prefix = &base[..base.len().min(48 - suffix.len())];
        let name = format!("{prefix}{suffix}");
        if !manifest.accounts.iter().any(|a| a.alias == name) {
            return Some(name);
        }
    }
    None
}
fn next_auto_alias(manifest: &AccountsManifest) -> String {
    for n in 1u32.. {
        let candidate = format!("account-{n}");
        if !manifest.accounts.iter().any(|a| a.alias == candidate) {
            return candidate;
        }
    }
    "account".into()
}
