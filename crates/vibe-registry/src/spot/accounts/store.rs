//! On-disk private account/session/key storage and isolated disposable history cache
//! under `<settings_dir>/tg/` (`PROP-088#TG-CACHE`, `PROP-086#SPOT-ACCESS`).
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-CACHE");

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use vibe_core::spot::SpotSecret;
use vibe_safefs::ensure_safe_component;

use crate::spot::transport::{PeerId, SessionToken};

use super::{AccountProfile, SpotAccountError, StoredKeyRecord};

pub const DEFAULT_MAX_CACHE_BYTES: u64 = 64 * 1024 * 1024;
const LOCK_TIMEOUT: Duration = Duration::from_secs(10);
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct AccountsManifest {
    pub schema: u32,
    pub default_account_id: Option<String>,
    #[serde(default)]
    pub accounts: Vec<AccountProfile>,
}

impl AccountsManifest {
    pub(crate) fn empty() -> Self {
        Self {
            schema: 1,
            default_account_id: None,
            accounts: Vec::new(),
        }
    }
}

/// Physical layout under `<settings_dir>/tg/`.
#[derive(Debug, Clone)]
pub struct SpotStorageLayout {
    root: PathBuf,
    max_cache_bytes: u64,
}

pub(crate) struct FileLockGuard(PathBuf);

impl Drop for FileLockGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

impl SpotStorageLayout {
    pub fn from_settings_dir(settings_dir: impl AsRef<Path>) -> Self {
        Self {
            root: settings_dir.as_ref().join("tg"),
            max_cache_bytes: DEFAULT_MAX_CACHE_BYTES,
        }
    }

    pub fn with_max_cache_bytes(mut self, max_bytes: u64) -> Self {
        self.max_cache_bytes = max_bytes;
        self
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn private_dir(&self) -> PathBuf {
        self.root.join("private")
    }

    pub fn sessions_dir(&self) -> PathBuf {
        self.private_dir().join("sessions")
    }

    pub fn keys_dir(&self) -> PathBuf {
        self.private_dir().join("keys")
    }

    pub fn accounts_file(&self) -> PathBuf {
        self.private_dir().join("accounts.toml")
    }

    pub fn cache_root(&self) -> PathBuf {
        self.root.join("cache")
    }

    pub fn max_cache_bytes(&self) -> u64 {
        self.max_cache_bytes
    }

    pub fn session_path(&self, account_id: &str) -> Result<PathBuf, SpotAccountError> {
        validate_id_component(account_id, "account_id")?;
        Ok(self.sessions_dir().join(format!("{account_id}.session")))
    }

    pub fn key_path(&self, key_ref: &str) -> Result<PathBuf, SpotAccountError> {
        validate_id_component(key_ref, "key_ref")?;
        Ok(self.keys_dir().join(format!("{key_ref}.json")))
    }

    pub fn persistent_peer_cache_dir(&self) -> PathBuf {
        self.private_dir().join("peer-cache")
    }
    pub fn peer_cache_path(&self, id: &str) -> Result<PathBuf, SpotAccountError> {
        validate_id_component(id, "account_id")?;
        Ok(self.persistent_peer_cache_dir().join(format!("{id}.cache")))
    }
    pub fn peer_cache_dir(
        &self,
        account_id: &str,
        peer_id: &PeerId,
    ) -> Result<PathBuf, SpotAccountError> {
        validate_id_component(account_id, "account_id")?;
        validate_id_component(&peer_id.0, "peer_id")?;
        Ok(self.cache_root().join(account_id).join(&peer_id.0))
    }

    pub fn account_cache_dir(&self, account_id: &str) -> Result<PathBuf, SpotAccountError> {
        validate_id_component(account_id, "account_id")?;
        Ok(self.cache_root().join(account_id))
    }

    pub(crate) fn lock_private(&self) -> Result<FileLockGuard, SpotAccountError> {
        ensure_private_dir(&self.root)?;
        ensure_private_dir(&self.private_dir())?;
        let lock_path = self.private_dir().join("accounts.lock");
        let deadline = Instant::now() + LOCK_TIMEOUT;
        loop {
            match open_private_new(&lock_path) {
                Ok(_) => return Ok(FileLockGuard(lock_path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    if Instant::now() >= deadline {
                        return Err(SpotAccountError::LockTimeout);
                    }
                    thread::sleep(Duration::from_millis(5));
                }
                Err(e) => return Err(SpotAccountError::Storage(e.to_string())),
            }
        }
    }

    pub(crate) fn read_manifest(&self) -> Result<AccountsManifest, SpotAccountError> {
        let path = self.accounts_file();
        if !path.is_file() {
            return Ok(AccountsManifest::empty());
        }
        let raw =
            fs::read_to_string(&path).map_err(|e| SpotAccountError::Storage(e.to_string()))?;
        let manifest: AccountsManifest =
            toml::from_str(&raw).map_err(|e| SpotAccountError::CorruptState(e.to_string()))?;
        if manifest.schema != 1 {
            return Err(SpotAccountError::CorruptState(format!(
                "unsupported accounts schema {}",
                manifest.schema
            )));
        }
        Ok(manifest)
    }

    pub(crate) fn write_manifest(
        &self,
        manifest: &AccountsManifest,
    ) -> Result<(), SpotAccountError> {
        ensure_private_dir(&self.root)?;
        ensure_private_dir(&self.private_dir())?;
        let text = toml::to_string_pretty(manifest)
            .map_err(|e| SpotAccountError::Storage(e.to_string()))?;
        write_private_atomic(&self.accounts_file(), text.as_bytes())
    }

    pub(crate) fn write_session(
        &self,
        account_id: &str,
        session: &SessionToken,
    ) -> Result<(), SpotAccountError> {
        ensure_private_dir(&self.root)?;
        ensure_private_dir(&self.private_dir())?;
        ensure_private_dir(&self.sessions_dir())?;
        let path = self.session_path(account_id)?;
        let bytes =
            serde_json::to_vec(session).map_err(|e| SpotAccountError::Storage(e.to_string()))?;
        write_private_atomic(&path, &bytes)
    }

    pub(crate) fn delete_session(&self, account_id: &str) -> Result<(), SpotAccountError> {
        let path = self.session_path(account_id)?;
        if path.is_file() {
            fs::remove_file(&path).map_err(|e| SpotAccountError::Storage(e.to_string()))?;
        }
        Ok(())
    }

    /// Private locator for a plain invite-based enrollment. Never a decryption key.
    fn plain_locator_path(&self, alias: &str, repo_id: &str) -> Result<PathBuf, SpotAccountError> {
        validate_alias(alias)?;
        validate_id_component(repo_id, "repo_id")?;
        Ok(self
            .private_dir()
            .join("locators")
            .join(alias)
            .join(repo_id))
    }
    pub(crate) fn store_plain_invite(
        &self,
        alias: &str,
        repo: &str,
        invite: &str,
    ) -> Result<(), SpotAccountError> {
        let path = self.plain_locator_path(alias, repo)?;
        write_private_atomic(&path, invite.as_bytes())
    }
    pub(crate) fn plain_invite(&self, alias: &str, repo: &str) -> Result<String, SpotAccountError> {
        fs::read_to_string(self.plain_locator_path(alias, repo)?)
            .map_err(|_| SpotAccountError::CorruptState("private chat locator unavailable".into()))
    }
    pub fn write_key_record(&self, record: &StoredKeyRecord) -> Result<(), SpotAccountError> {
        ensure_private_dir(&self.root)?;
        ensure_private_dir(&self.private_dir())?;
        ensure_private_dir(&self.keys_dir())?;
        let path = self.key_path(&record.key_ref)?;
        let bytes = serde_json::to_vec_pretty(record)
            .map_err(|e| SpotAccountError::Storage(e.to_string()))?;
        write_private_atomic(&path, &bytes)
    }

    pub fn read_key_record(&self, key_ref: &str) -> Result<StoredKeyRecord, SpotAccountError> {
        let path = self.key_path(key_ref)?;
        if !path.is_file() {
            return Err(SpotAccountError::KeyNotFound {
                key_ref: key_ref.to_string(),
            });
        }
        let bytes = fs::read(&path).map_err(|e| SpotAccountError::Storage(e.to_string()))?;
        serde_json::from_slice(&bytes)
            .map_err(|_| SpotAccountError::CorruptState("invalid stored key record".into()))
    }

    /// Lookup by logical repository identity, never by a path taken from a document.
    pub(crate) fn message_key(
        &self,
        repo_id: &str,
    ) -> Result<Option<StoredKeyRecord>, SpotAccountError> {
        let entries = match fs::read_dir(self.keys_dir()) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => {
                return Err(SpotAccountError::CorruptState(
                    "private key directory unavailable".into(),
                ));
            }
        };
        let mut found: Option<StoredKeyRecord> = None;
        for entry in entries {
            let entry = entry.map_err(|_| {
                SpotAccountError::CorruptState("unreadable private key entry".into())
            })?;
            if !entry
                .file_type()
                .map_err(|_| SpotAccountError::CorruptState("unreadable private key type".into()))?
                .is_file()
            {
                continue;
            }
            let file = entry.file_name();
            let Some(key_ref) = file.to_str().and_then(|s| s.strip_suffix(".json")) else {
                continue;
            };
            let record = self.read_key_record(key_ref)?;
            if record.repo_id != repo_id {
                continue;
            }
            if found
                .as_ref()
                .is_some_and(|r| r.key_b64.0 != record.key_b64.0)
            {
                return Err(SpotAccountError::CorruptState(
                    "multiple keys for linked repository; pass its access file".into(),
                ));
            }
            found = Some(record);
        }
        Ok(found)
    }
    pub fn delete_key_record(&self, key_ref: &str) -> Result<(), SpotAccountError> {
        let path = self.key_path(key_ref)?;
        if path.is_file() {
            fs::remove_file(&path).map_err(|e| SpotAccountError::Storage(e.to_string()))?;
        }
        Ok(())
    }

    /// Write one disposable history cache entry under `cache/<account_id>/<peer_id>/<name>`.
    /// Enforces `max_cache_bytes` across the peer cache directory before writing.
    pub fn write_peer_cache_file(
        &self,
        account_id: &str,
        peer_id: &PeerId,
        file_name: &str,
        bytes: &[u8],
    ) -> Result<PathBuf, SpotAccountError> {
        validate_cache_file_name(file_name)?;
        let dir = self.peer_cache_dir(account_id, peer_id)?;
        ensure_private_dir(&self.root)?;
        ensure_private_dir(&self.cache_root())?;
        ensure_private_dir(&self.account_cache_dir(account_id)?)?;
        ensure_private_dir(&dir)?;
        let target = dir.join(file_name);
        let existing_file_len = fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
        let total = dir_size_bytes(&self.cache_root())?;
        let projected = total
            .saturating_sub(existing_file_len)
            .saturating_add(bytes.len() as u64);
        if projected > self.max_cache_bytes {
            return Err(SpotAccountError::CacheLimitExceeded {
                projected_bytes: projected,
                limit_bytes: self.max_cache_bytes,
            });
        }
        write_private_atomic(&target, bytes)?;
        Ok(target)
    }

    /// Read one disposable history cache entry strictly from `cache/<account_id>/<peer_id>/<name>`.
    pub fn read_peer_cache_file(
        &self,
        account_id: &str,
        peer_id: &PeerId,
        file_name: &str,
    ) -> Result<Option<Vec<u8>>, SpotAccountError> {
        validate_cache_file_name(file_name)?;
        let path = self.peer_cache_dir(account_id, peer_id)?.join(file_name);
        if !path.is_file() {
            return Ok(None);
        }
        let bytes = fs::read(&path).map_err(|e| SpotAccountError::Storage(e.to_string()))?;
        Ok(Some(bytes))
    }

    /// Clear disposable history cache for one `(account_id, peer_id)` only.
    /// Never touches sessions, keys, `accounts.toml`, or remote Telegram state.
    pub fn clear_peer_cache(
        &self,
        account_id: &str,
        peer_id: &PeerId,
    ) -> Result<u64, SpotAccountError> {
        let dir = self.peer_cache_dir(account_id, peer_id)?;
        remove_dir_returning_bytes(&dir)
    }

    /// Clear disposable history cache for one account across all its connected peers.
    pub fn clear_account_cache(&self, account_id: &str) -> Result<u64, SpotAccountError> {
        let dir = self.account_cache_dir(account_id)?;
        remove_dir_returning_bytes(&dir)
    }

    /// Clear all disposable history caches under `<settings_dir>/tg/cache/`.
    pub fn clear_all_cache(&self) -> Result<u64, SpotAccountError> {
        remove_dir_returning_bytes(&self.cache_root())
    }

    pub fn peer_cache_bytes(
        &self,
        account_id: &str,
        peer_id: &PeerId,
    ) -> Result<u64, SpotAccountError> {
        dir_size_bytes(&self.peer_cache_dir(account_id, peer_id)?)
    }

    /// Total footprint of the disposable cache, including orphaned account directories.
    pub fn total_cache_bytes(&self) -> Result<u64, SpotAccountError> {
        dir_size_bytes(&self.cache_root())
    }

    pub fn account_cache_bytes(&self, account_id: &str) -> Result<u64, SpotAccountError> {
        let dir = self.account_cache_dir(account_id)?;
        dir_size_bytes(&dir)
    }
}

pub(crate) fn validate_id_component(
    value: &str,
    field: &'static str,
) -> Result<(), SpotAccountError> {
    if value.is_empty()
        || value.len() > 96
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        || ensure_safe_component(value).is_err()
    {
        return Err(SpotAccountError::InvalidIdentifier { field });
    }
    Ok(())
}

fn validate_cache_file_name(name: &str) -> Result<(), SpotAccountError> {
    validate_id_component(name, "cache_file")
}

pub(crate) fn validate_alias(alias: &str) -> Result<(), SpotAccountError> {
    if alias.is_empty()
        || alias.len() > 48
        || !alias
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(SpotAccountError::InvalidAlias);
    }
    Ok(())
}

pub(crate) fn generate_random_id(prefix: &str) -> Result<String, SpotAccountError> {
    let mut raw = [0u8; 8];
    getrandom::fill(&mut raw)
        .map_err(|e| SpotAccountError::Storage(format!("random id error: {e}")))?;
    let mut out = String::with_capacity(prefix.len() + 17);
    out.push_str(prefix);
    out.push('_');
    for byte in raw {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    Ok(out)
}

pub(crate) fn generate_secret_key_b64() -> Result<SpotSecret, SpotAccountError> {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let mut raw = [0u8; 32];
    getrandom::fill(&mut raw)
        .map_err(|e| SpotAccountError::Storage(format!("random key error: {e}")))?;
    Ok(SpotSecret(STANDARD.encode(raw)))
}

pub(crate) fn ensure_private_dir(path: &Path) -> Result<(), SpotAccountError> {
    fs::create_dir_all(path).map_err(|e| SpotAccountError::Storage(e.to_string()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))
            .map_err(|e| SpotAccountError::Storage(e.to_string()))?;
    }
    Ok(())
}

fn open_private_new(path: &Path) -> std::io::Result<fs::File> {
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path)
}

pub(crate) fn write_private_atomic(path: &Path, bytes: &[u8]) -> Result<(), SpotAccountError> {
    let parent = path.parent().unwrap_or(Path::new("."));
    ensure_private_dir(parent)?;
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".spot-tmp-{}-{seq}", std::process::id()));
    let mut file = open_private_new(&tmp).map_err(|e| SpotAccountError::Storage(e.to_string()))?;
    let result = (|| -> std::io::Result<()> {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&tmp);
        return Err(SpotAccountError::Storage(e.to_string()));
    }
    Ok(())
}

fn dir_size_bytes(dir: &Path) -> Result<u64, SpotAccountError> {
    if !dir.exists() {
        return Ok(0);
    }
    let mut total = 0u64;
    for entry in walkdir::WalkDir::new(dir) {
        let entry = entry.map_err(|e| SpotAccountError::Storage(e.to_string()))?;
        if entry.file_type().is_file() {
            let meta = entry
                .metadata()
                .map_err(|e| SpotAccountError::Storage(e.to_string()))?;
            total = total.saturating_add(meta.len());
        }
    }
    Ok(total)
}

fn remove_dir_returning_bytes(dir: &Path) -> Result<u64, SpotAccountError> {
    if !dir.exists() {
        return Ok(0);
    }
    let reclaimed = dir_size_bytes(dir)?;
    fs::remove_dir_all(dir).map_err(|e| SpotAccountError::Storage(e.to_string()))?;
    Ok(reclaimed)
}
