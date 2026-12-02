//! Account-specific local secret storage. Backend errors never include secret material.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ACCESS");
use super::SpotAccountError;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use ring::{aead, pbkdf2};
use std::num::NonZeroU32;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};
pub(crate) const PREFIX: &str = "vibe-tg-sealed-v1:";
fn unavailable() -> SpotAccountError {
    SpotAccountError::KeyringUnavailable("secret storage is inaccessible; unlock the OS keyring or explicitly enroll with --allow-file-session".into())
}
fn invalid() -> SpotAccountError {
    SpotAccountError::CorruptState(
        "account protection data is invalid or cannot be authenticated".into(),
    )
}
/// OS secret storage capability injected at the composition boundary.
/// ```
/// use vibe_registry::spot::accounts::{MemoryOsKeyring,OsKeyringStore};
/// let store=MemoryOsKeyring::default();
/// assert!(store.get_secret("missing")?.is_none());
/// # Ok::<(),vibe_registry::spot::accounts::SpotAccountError>(())
/// ```
pub trait OsKeyringStore: Send + Sync {
    fn probe(&self) -> Result<(), SpotAccountError> {
        self.get_secret("availability-probe").map(|_| ())
    }
    fn get_secret(&self, key: &str) -> Result<Option<String>, SpotAccountError>;
    fn set_secret(&self, key: &str, value: &str) -> Result<(), SpotAccountError>;
    fn delete_secret(&self, key: &str) -> Result<(), SpotAccountError>;
    fn backend_name(&self) -> &'static str;
}
#[derive(Default)]
pub struct SystemOsKeyring;
// The sync keyring facade may drive its own async runtime. Keep it off caller runtimes.
fn system<T: Send>(
    key: &str,
    op: impl FnOnce(keyring::Entry) -> Result<T, keyring::Error> + Send,
) -> Result<T, SpotAccountError> {
    std::thread::scope(|scope| {
        scope
            .spawn(move || op(keyring::Entry::new("org.vibevm.telegram", key)?))
            .join()
    })
    .map_err(|_| unavailable())?
    .map_err(|_| unavailable())
}
impl OsKeyringStore for SystemOsKeyring {
    fn probe(&self) -> Result<(), SpotAccountError> {
        let id = format!("availability-probe-{}", STANDARD.encode(random::<16>()?));
        self.set_secret(&id, "probe")?;
        self.delete_secret(&id)
    }
    fn get_secret(&self, k: &str) -> Result<Option<String>, SpotAccountError> {
        system(k, |e| match e.get_password() {
            Ok(s) => Ok(Some(s)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e),
        })
    }
    fn set_secret(&self, k: &str, v: &str) -> Result<(), SpotAccountError> {
        system(k, |e| e.set_password(v))
    }
    fn delete_secret(&self, k: &str) -> Result<(), SpotAccountError> {
        system(k, |e| match e.delete_credential() {
            Err(keyring::Error::NoEntry) => Ok(()),
            other => other,
        })
    }
    fn backend_name(&self) -> &'static str {
        "system"
    }
}
#[derive(Default)]
pub struct MemoryOsKeyring(Mutex<BTreeMap<String, String>>);
impl OsKeyringStore for MemoryOsKeyring {
    fn get_secret(&self, k: &str) -> Result<Option<String>, SpotAccountError> {
        Ok(self.0.lock().map_err(|_| unavailable())?.get(k).cloned())
    }
    fn set_secret(&self, k: &str, v: &str) -> Result<(), SpotAccountError> {
        self.0
            .lock()
            .map_err(|_| unavailable())?
            .insert(k.into(), v.into());
        Ok(())
    }
    fn delete_secret(&self, k: &str) -> Result<(), SpotAccountError> {
        self.0.lock().map_err(|_| unavailable())?.remove(k);
        Ok(())
    }
    fn backend_name(&self) -> &'static str {
        "memory"
    }
}
#[derive(Default)]
pub struct UnavailableOsKeyring;
impl OsKeyringStore for UnavailableOsKeyring {
    fn get_secret(&self, _: &str) -> Result<Option<String>, SpotAccountError> {
        Err(unavailable())
    }
    fn set_secret(&self, _: &str, _: &str) -> Result<(), SpotAccountError> {
        Err(unavailable())
    }
    fn delete_secret(&self, _: &str) -> Result<(), SpotAccountError> {
        Err(unavailable())
    }
    fn backend_name(&self) -> &'static str {
        "unavailable"
    }
}
pub struct FileMockOsKeyring {
    path: PathBuf,
}
impl FileMockOsKeyring {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }
    pub fn beside_mock_state(path: &Path) -> Self {
        let mut p = path.as_os_str().to_owned();
        p.push(".keyring.json");
        Self::new(p)
    }
    fn transaction<T>(
        &self,
        write: bool,
        op: impl FnOnce(&mut BTreeMap<String, String>) -> T,
    ) -> Result<T, SpotAccountError> {
        let mut p = self.path.as_os_str().to_owned();
        p.push(".lock");
        let lock = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(p)
            .map_err(|_| unavailable())?;
        lock.lock().map_err(|_| unavailable())?;
        let mut entries = match fs::read(&self.path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| invalid())?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
            Err(_) => return Err(unavailable()),
        };
        let result = op(&mut entries);
        if write {
            let data = serde_json::to_vec(&entries).map_err(|_| invalid())?;
            let parent = self
                .path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            let mut f = tempfile::NamedTempFile::new_in(parent).map_err(|_| unavailable())?;
            use std::io::Write;
            f.write_all(&data)
                .and_then(|()| f.as_file().sync_all())
                .map_err(|_| unavailable())?;
            f.persist(&self.path).map_err(|_| unavailable())?;
        }
        Ok(result)
    }
}
impl OsKeyringStore for FileMockOsKeyring {
    fn get_secret(&self, k: &str) -> Result<Option<String>, SpotAccountError> {
        self.transaction(false, |m| m.get(k).cloned())
    }
    fn set_secret(&self, k: &str, v: &str) -> Result<(), SpotAccountError> {
        self.transaction(true, |m| {
            m.insert(k.into(), v.into());
        })
    }
    fn delete_secret(&self, k: &str) -> Result<(), SpotAccountError> {
        self.transaction(true, |m| {
            m.remove(k);
        })
    }
    fn backend_name(&self) -> &'static str {
        "file-mock"
    }
}
pub(crate) fn random<const N: usize>() -> Result<[u8; N], SpotAccountError> {
    let mut b = [0; N];
    getrandom::fill(&mut b).map_err(|_| invalid())?;
    Ok(b)
}
pub(crate) fn master(k: &dyn OsKeyringStore, id: &str) -> Result<[u8; 32], SpotAccountError> {
    let key = k
        .get_secret(&format!("account-key:{id}"))?
        .ok_or_else(invalid)?;
    STANDARD
        .decode(key)
        .map_err(|_| invalid())?
        .try_into()
        .map_err(|_| invalid())
}
pub fn seal_with_account_key(
    key: &[u8; 32],
    aad: &[u8],
    plaintext: &[u8],
) -> Result<String, SpotAccountError> {
    let nonce = random::<12>()?;
    let aead = aead::LessSafeKey::new(
        aead::UnboundKey::new(&aead::CHACHA20_POLY1305, key).map_err(|_| invalid())?,
    );
    let mut ct = plaintext.to_vec();
    aead.seal_in_place_append_tag(
        aead::Nonce::assume_unique_for_key(nonce),
        aead::Aad::from(aad),
        &mut ct,
    )
    .map_err(|_| invalid())?;
    Ok(format!(
        "{PREFIX}{}",
        STANDARD.encode([nonce.as_slice(), &ct].concat())
    ))
}
pub fn unseal_with_account_key(
    key: &[u8; 32],
    aad: &[u8],
    blob: &str,
) -> Result<Vec<u8>, SpotAccountError> {
    let bytes = STANDARD
        .decode(blob.strip_prefix(PREFIX).ok_or_else(invalid)?)
        .map_err(|_| invalid())?;
    let (nonce, ct) = bytes.split_at_checked(12).ok_or_else(invalid)?;
    let mut ct = ct.to_vec();
    let aead = aead::LessSafeKey::new(
        aead::UnboundKey::new(&aead::CHACHA20_POLY1305, key).map_err(|_| invalid())?,
    );
    let plain = aead
        .open_in_place(
            aead::Nonce::try_assume_unique_for_key(nonce).map_err(|_| invalid())?,
            aead::Aad::from(aad),
            &mut ct,
        )
        .map_err(|_| invalid())?;
    Ok(plain.to_vec())
}
fn iterations() -> NonZeroU32 {
    NonZeroU32::new(100_000).unwrap_or(NonZeroU32::MIN)
}
pub(super) fn pin_value(pin: &str) -> Result<String, SpotAccountError> {
    if pin.chars().count() < 4 {
        return Err(SpotAccountError::Storage(
            "PIN must contain at least four characters".into(),
        ));
    }
    let salt = random::<16>()?;
    let mut tag = [0; 32];
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        iterations(),
        &salt,
        pin.as_bytes(),
        &mut tag,
    );
    Ok(format!(
        "v1:{}:{}",
        STANDARD.encode(salt),
        STANDARD.encode(tag)
    ))
}
pub(super) fn verify_pin(value: &str, pin: &str) -> Result<bool, SpotAccountError> {
    let (s, t) = value
        .strip_prefix("v1:")
        .and_then(|s| s.split_once(':'))
        .ok_or_else(invalid)?;
    let salt = STANDARD.decode(s).map_err(|_| invalid())?;
    let tag = STANDARD.decode(t).map_err(|_| invalid())?;
    if salt.len() != 16 || tag.len() != 32 {
        return Err(invalid());
    }
    Ok(pbkdf2::verify(
        pbkdf2::PBKDF2_HMAC_SHA256,
        iterations(),
        &salt,
        pin.as_bytes(),
        &tag,
    )
    .is_ok())
}

pub fn keyring_install_hint() -> &'static str {
    if cfg!(target_os = "linux") {
        "Install and run a Secret Service provider (gnome-keyring: sudo apt install gnome-keyring, sudo dnf install gnome-keyring, or sudo pacman -S gnome-keyring; alternatively KWallet or KeePassXC with Secret Service enabled). On headless Linux use dbus-run-session with a running provider, or choose --no-keyring."
    } else if cfg!(target_os = "macos") {
        "Unlock the login Keychain with security unlock-keychain and allow Keychain access when prompted."
    } else if cfg!(windows) {
        "Check that Windows Credential Manager is running and accessible from this user profile."
    } else {
        "Use an available credential store or explicitly select --no-keyring."
    }
}
