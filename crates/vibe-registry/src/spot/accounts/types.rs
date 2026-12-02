//! Public types and error definitions for Spot multi-account management.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-ACCOUNT");

use std::fmt;

use serde::{Deserialize, Serialize};
use vibe_core::manifest::RegistrySection;
use vibe_core::spot::SpotSecret;

use crate::spot::transport::{AccountInfo, SessionToken, TelegramError};

/// User-facing notice required by `PROP-088#TG-CACHE`.
pub const PLAINTEXT_CACHE_NOTICE: &str = "Spot history cache under $VIBE_SETTINGS/tg/cache is stored unencrypted on disk (owner-only permissions) and may be included in local backups; clearing it never logs out or removes keys.";

/// Stable persisted metadata for one logged-in Telegram user account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountProfile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,

    #[serde(default)]
    pub protection: AccountProtection,
    #[serde(default)]
    pub write_pin_enabled: bool,
    /// Immutable local identifier keying session and cache files; never migrates.
    pub account_id: String,
    /// User-facing alias. First account defaults to `"default"`.
    pub alias: String,
    /// Telegram-side public user identifier.
    pub user_id: String,
    /// Human display label returned by Telegram.
    pub display_name: String,
}

/// Account pinned at the start of an operation; immune to concurrent `set_default`.
#[derive(Clone, PartialEq, Eq)]
pub struct PinnedAccount {
    pub username: Option<String>,

    pub account_id: String,
    pub alias: String,
    pub user_id: String,
    pub display_name: String,
    pub session: SessionToken,
}

impl fmt::Debug for PinnedAccount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PinnedAccount")
            .field("account_id", &self.account_id)
            .field("alias", &self.alias)
            .field("user_id", &self.user_id)
            .field("display_name", &self.display_name)
            .field("session", &self.session)
            .finish()
    }
}

/// Private decryption key & optional private invite stored outside disposable cache.
#[derive(Clone, Serialize, Deserialize)]
pub struct StoredKeyRecord {
    pub key_ref: String,
    pub repo_id: String,
    pub key_b64: SpotSecret,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invite: Option<SpotSecret>,
}

impl fmt::Debug for StoredKeyRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StoredKeyRecord")
            .field("key_ref", &self.key_ref)
            .field("repo_id", &self.repo_id)
            .field("key_b64", &self.key_b64)
            .field("invite", &self.invite.as_ref().map(|_| "[REDACTED]"))
            .finish()
    }
}

/// Read-only view of one account returned by `list` / `status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountSummary {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,

    pub protection: AccountProtection,
    pub write_pin_enabled: bool,
    pub account_id: String,
    pub alias: String,
    pub is_default: bool,
    pub user_id: String,
    pub display_name: String,
    pub session_present: bool,
    pub cache_bytes: u64,
}

/// Result of checking live session state on the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LiveSessionState {
    Active(AccountInfo),
    Revoked,
    Offline,
    Unreachable(String),
}

/// What happened to the portable `default` binding when deleting an account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeleteDefaultOutcome {
    Unchanged,
    PromotedToSoleRemaining { account_id: String, alias: String },
    ReassignedToChosen { account_id: String, alias: String },
    NoAccountsRemaining,
}

/// Outcome of `logout_revoke` or `forget_local`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogoutReport {
    #[serde(default)]
    pub display_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,

    pub account_id: String,
    pub alias: String,
    pub revoked_on_server: bool,
    pub local_removed: bool,
    pub default_outcome: DeleteDefaultOutcome,
    pub affected_registries: Vec<String>,
}

/// Outcome of `rename_account`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenameReport {
    #[serde(default)]
    pub display_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,

    pub account_id: String,
    pub old_alias: String,
    pub new_alias: String,
    pub affected_registries: Vec<String>,
}

/// Outcome of importing a `SpotAccessFile`.
#[derive(Debug, Clone)]
pub struct ImportedAccess {
    pub repo_id: String,
    pub key_ref: String,
    pub locator_ref: String,
    pub registry_entry: RegistrySection,
}

/// Interactive credential prompt abstraction (never passes secrets via CLI arguments).
///
/// ```
/// use vibe_registry::spot::accounts::{LoginPrompt, SpotAccountError};
///
/// struct StubPrompt;
/// impl LoginPrompt for StubPrompt {
///     fn prompt_phone(&mut self) -> Result<Option<String>, SpotAccountError> { Ok(None) }
///     fn prompt_code(&mut self) -> Result<Option<String>, SpotAccountError> { Ok(None) }
///     fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> { Ok(None) }
/// }
///
/// let mut p = StubPrompt;
/// assert_eq!(p.prompt_phone().unwrap(), None);
/// ```
pub trait LoginPrompt {
    fn code_delivery(&mut self, _hint: &str) {}
    fn prompt_phone(&mut self) -> Result<Option<String>, SpotAccountError>;
    fn prompt_code(&mut self) -> Result<Option<String>, SpotAccountError>;
    fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError>;
}

/// Secret-free errors for Spot account and local state management.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-ACCOUNT")]
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SpotAccountError {
    #[error(
        "OS keyring unavailable: {0} (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-ACCOUNT)"
    )]
    KeyringUnavailable(String),
    #[error("{hint} (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-ACCOUNT)")]
    LoginRequired { hint: String },
    #[error(
        "Telegram login cancelled by user (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-ACCOUNT)"
    )]
    Cancelled,
    #[error(
        "Telegram account `{alias}` not found (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-ACCOUNT)"
    )]
    AccountNotFound { alias: String },
    #[error(
        "Telegram account alias `{alias}` already exists (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-ACCOUNT)"
    )]
    AliasAlreadyExists { alias: String },
    #[error(
        "invalid account alias (use 1..=48 ASCII alphanumeric, `-`, or `_`; spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-ACCOUNT)"
    )]
    InvalidAlias,
    #[error(
        "cannot rename an account to reserved alias `default`; use `vibe tg default <name>` (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-DEFAULT)"
    )]
    ReservedDefaultAlias,
    #[error(
        "invalid identifier in `{field}` (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-ACCOUNT)"
    )]
    InvalidIdentifier { field: &'static str },
    #[error(
        "removing default account with multiple remaining accounts requires selecting a new default (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-DEFAULT)"
    )]
    DefaultSelectionRequired { candidates: Vec<String> },
    #[error(
        "local session file is missing or unreadable for account `{account}` (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-ACCOUNT)"
    )]
    SessionMissing { account: String },
    #[error(
        "stored Spot key `{key_ref}` not found (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ACCESS)"
    )]
    KeyNotFound { key_ref: String },
    #[error(
        "invalid Spot access file: {0} (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ACCESS)"
    )]
    InvalidAccessFile(String),
    #[error(
        "Spot history cache limit exceeded ({projected_bytes} > {limit_bytes} bytes; spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-CACHE)"
    )]
    CacheLimitExceeded {
        projected_bytes: u64,
        limit_bytes: u64,
    },
    #[error(
        "cannot revoke Telegram session on server while offline; use `vibe tg remove` to forget locally (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-ACCOUNT)"
    )]
    CannotRevokeOffline,
    #[error(
        "timed out waiting for Spot private state lock (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-ACCOUNT)"
    )]
    LockTimeout,
    #[error(
        "corrupt Spot local state: {0} (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-ACCOUNT)"
    )]
    CorruptState(String),
    #[error(
        "Spot storage error: {0} (spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-ACCOUNT)"
    )]
    Storage(String),
    #[error(transparent)]
    Transport(#[from] TelegramError),
}

/// Interaction provided by the initiating terminal, never by a transport.
/// ```
/// use vibe_registry::spot::accounts::{QrLoginPrompt, SpotAccountError};
/// struct Cancel;
/// impl QrLoginPrompt for Cancel {
///     fn show_qr_code(&mut self, _: &str, _: i64, _: bool) -> Result<(), SpotAccountError> { Ok(()) }
///     fn wait_poll_or_cancelled(&mut self) -> Result<bool, SpotAccountError> { Ok(false) }
///     fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> { Ok(None) }
/// }
/// assert!(!Cancel.wait_poll_or_cancelled()?);
/// # Ok::<(), SpotAccountError>(())
/// ```
pub trait QrLoginPrompt {
    fn show_qr_code(
        &mut self,
        uri: &str,
        expires_unix: i64,
        refreshed: bool,
    ) -> Result<(), SpotAccountError>;
    fn wait_poll_or_cancelled(&mut self) -> Result<bool, SpotAccountError>;
    fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError>;
}
/// Operation-scoped account presence check, invoked only on a Spot query.
/// ```
/// use vibe_registry::spot::{accounts::{AccountManager, SpotAccountError, SpotLoginHook}, transport::TelegramTransport};
/// struct RequireExisting;
/// impl SpotLoginHook for RequireExisting {
///     fn ensure_logged_in(&self, root: &std::path::Path, alias: Option<&str>, _: &dyn TelegramTransport) -> Result<(), SpotAccountError> {
///         AccountManager::from_settings_dir(root).resolve_account_for_op(alias).map(|_| ())
///     }
/// }
/// # fn configure(r: vibe_registry::MultiRegistryResolver) {
/// let _resolver = r.with_spot_login_hook(std::sync::Arc::new(RequireExisting));
/// # }
/// ```
pub trait SpotLoginHook: Send + Sync {
    fn ensure_logged_in(
        &self,
        settings_dir: &std::path::Path,
        requested_account: Option<&str>,
        transport: &dyn crate::spot::transport::TelegramTransport,
    ) -> Result<(), SpotAccountError>;
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountProtection {
    OsKeyring,
    #[default]
    FileOnly,
}

impl AccountProtection {
    pub fn label(self) -> &'static str {
        match self {
            Self::OsKeyring => "os_keyring",
            Self::FileOnly => "file_only",
        }
    }
}

/// Human-readable identity; local aliases and Telegram handles are distinct names.
pub fn format_account_identity(
    alias: &str,
    display_name: &str,
    username: Option<&str>,
    account_id: &str,
) -> String {
    let handle = username
        .map(|u| format!(", @{}", u.trim_start_matches('@')))
        .unwrap_or_default();
    format!("{alias} ({display_name}{handle}, account={alias}, id={account_id})")
}

impl PinnedAccount {
    pub fn identity(&self) -> String {
        format_account_identity(
            &self.alias,
            &self.display_name,
            self.username.as_deref(),
            &self.account_id,
        )
    }
}

impl AccountSummary {
    pub fn identity(&self) -> String {
        format_account_identity(
            &self.alias,
            &self.display_name,
            self.username.as_deref(),
            &self.account_id,
        )
    }
}

impl AccountProfile {
    pub fn identity(&self) -> String {
        format_account_identity(
            &self.alias,
            &self.display_name,
            self.username.as_deref(),
            &self.account_id,
        )
    }
}

impl LogoutReport {
    pub fn identity(&self) -> String {
        format_account_identity(
            &self.alias,
            &self.display_name,
            self.username.as_deref(),
            &self.account_id,
        )
    }
}

impl RenameReport {
    pub fn identity(&self) -> String {
        format_account_identity(
            &self.new_alias,
            &self.display_name,
            self.username.as_deref(),
            &self.account_id,
        )
    }
}
