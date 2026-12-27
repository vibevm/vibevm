//! Agent credentials. Native bindings own authenticated encryption and keyring access.
#![deny(unsafe_code)]
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    path::Path,
    sync::Mutex,
    time::{Duration, Instant},
};
use vibe_safefs::{Pinned, Project};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Unavailable,
    Denied,
    Unreadable,
    Corrupt,
    Timeout,
    Stale,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Backend {
    SecretService,
    Keychain,
    Dpapi,
    HostKey,
}
impl Backend {
    pub fn protection_gap(self) -> bool {
        self == Self::HostKey
    }
    pub fn warning(self, ru: bool) -> Option<&'static str> {
        self.protection_gap().then_some(if ru {"Секреты хранятся в файле, защищённом только правами доступа: системного хранилища ключей на этом хосте нет."}else{"Secrets are kept in a file protected only by file permissions: this host has no system keyring."})
    }
    pub fn strength(self) -> &'static str {
        if self == Self::HostKey {
            "host-key"
        } else {
            "os-keychain"
        }
    }
}
/// Implementations must cancel native operations at the supplied absolute deadline.
/// None means missing or refused, never transport failure. Passwords never enter argv.
pub trait Keyring: Send + Sync {
    fn load(
        &self,
        backend: Backend,
        account: &str,
        deadline: Instant,
    ) -> Result<Option<[u8; 32]>, Failure>;
    fn store(
        &self,
        backend: Backend,
        account: &str,
        key: &[u8; 32],
        deadline: Instant,
    ) -> Result<(), Failure>;
}
/// Bind version, backend and credential name as authenticated associated data.
pub trait Cipher: Send + Sync {
    fn seal_base64(&self, key: &[u8; 32], aad: &str, value: &[u8]) -> Result<String, Failure>;
    fn open_base64(&self, key: &[u8; 32], aad: &str, payload: &str) -> Result<Vec<u8>, Failure>;
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    version: u8,
    backend: Backend,
    protection_gap: bool,
    payload: String,
}
const LIMIT: usize = 1024 * 1024;
struct Cached {
    signature: [u8; 32],
    until: Instant,
    value: Vec<u8>,
}
pub struct Credentials {
    vault: std::sync::Arc<Vault<'static>>,
    pub resolver: std::sync::Arc<crate::runtime::Resolver>,
}
impl Credentials {
    pub fn put(&self, id: &str, value: &crate::ProtectedValue) -> Result<(), Failure> {
        self.vault.put(id, &value.0)?;
        self.resolver.invalidate();
        Ok(())
    }
}
pub struct Vault<'a> {
    parent: std::path::PathBuf,
    backend: Backend,
    native: Option<&'a dyn Keyring>,
    cipher: &'a dyn Cipher,
    cache: Mutex<Option<Cached>>,
}
impl<'a> Vault<'a> {
    /// Pass None only on hosts without a system keyring. Never downgrade on access denial.
    pub fn new(
        parent: &Path,
        native: Option<(Backend, &'a dyn Keyring)>,
        cipher: &'a dyn Cipher,
    ) -> Self {
        Self {
            parent: parent.into(),
            backend: native.map_or(Backend::HostKey, |n| n.0),
            native: native.map(|n| n.1),
            cipher,
            cache: Mutex::new(None),
        }
    }
    /// Use the runtime cache for reads and invalidate it after successful rotations.
    pub fn runtime(self: std::sync::Arc<Self>) -> Credentials
    where
        Self: 'static,
    {
        let reader = self.clone();
        let resolver = crate::runtime::Resolver::new(std::sync::Arc::new(move |id, _| {
            reader
                .get(id)?
                .map(|bytes| String::from_utf8(bytes).map_err(|_| Failure::Unreadable))
                .transpose()
        }));
        Credentials {
            vault: self,
            resolver: std::sync::Arc::new(resolver),
        }
    }
    pub fn backend(&self) -> Backend {
        self.backend
    }
    fn root(&self) -> Result<Pinned, Failure> {
        let root = Project::open(&self.parent)
            .and_then(|p| p.root_dir())
            .map_err(|_| Failure::Unreadable)?;
        root.verify_user_owned_parent()
            .map_err(|_| Failure::Unreadable)?;
        Ok(root
            .private_child_rehardening("credentials", true)
            .map_err(|_| Failure::Unreadable)?
            .ok_or(Failure::Unreadable)?
            .0)
    }
    fn key(&self, root: &Pinned, backend: Backend, create: bool) -> Result<[u8; 32], Failure> {
        let deadline = Instant::now() + Duration::from_secs(3);
        let account = "vibe.agents.v1";
        let mut key = [0; 32];
        if backend == Backend::HostKey {
            if let Some(bytes) = root
                .read_private_metadata("host.key", 32)
                .map_err(|_| Failure::Unreadable)?
            {
                return bytes.as_slice().try_into().map_err(|_| Failure::Corrupt);
            }
            if !create {
                return Err(Failure::Unavailable);
            }
            getrandom::fill(&mut key).map_err(|_| Failure::Unavailable)?;
            Project::open(root.path())
                .map_err(|_| Failure::Unreadable)?
                .publish_new_in_with_mode(root, "host.key", &key, Some(0o600))
                .map_err(|_| Failure::Unreadable)?;
        } else {
            let ring = self.native.ok_or(Failure::Unavailable)?;
            if let Some(k) = ring.load(backend, account, deadline)? {
                return Ok(k);
            }
            if !create {
                return Err(Failure::Unavailable);
            }
            getrandom::fill(&mut key).map_err(|_| Failure::Unavailable)?;
            ring.store(backend, account, &key, deadline)?;
        }
        Ok(key)
    }
    fn plaintext_allowed(&self) -> bool {
        let path = self.parent.join("settings.toml");
        if self.native.is_some() || path.is_symlink() {
            return false;
        }
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| toml::from_str::<toml::Table>(&s).ok())
            .is_some_and(|t| {
                t.get("agents").and_then(|a| {
                    a.get("remote")?
                        .get("plaintext_credential_fallback")?
                        .as_str()
                }) == Some("plaintext")
            })
    }
    pub fn put(&self, id: &str, value: &[u8]) -> Result<(), Failure> {
        let mut cache = self.cache.lock().map_err(|_| Failure::Unavailable)?;
        *cache = None;
        let root = self.root()?;
        let _lock = root
            .private_lock("vault.lock")
            .map_err(|_| Failure::Unreadable)?;
        let name = format!("{:x}.json", Sha256::digest(id));
        let backend = self.backend;
        let sealed = self.key(&root, backend, true).and_then(|key| {
            self.cipher
                .seal_base64(&key, &format!("v1:{backend:?}:{name}"), value)
        });
        let (version, payload) = match sealed {
            Ok(payload) => (1, payload),
            Err(Failure::Unavailable) if self.plaintext_allowed() => (
                2,
                std::str::from_utf8(value)
                    .map_err(|_| Failure::Corrupt)?
                    .to_owned(),
            ),
            Err(e) => return Err(e),
        };
        let data = serde_json::to_vec(&Envelope {
            version,
            backend,
            protection_gap: backend.protection_gap(),
            payload,
        })
        .map_err(|_| Failure::Corrupt)?;
        if data.len() > LIMIT {
            return Err(Failure::Corrupt);
        }
        Project::open(root.path())
            .map_err(|_| Failure::Unreadable)?
            .write_atomic_in_with_mode(&root, &name, &data, Some(0o600))
            .map_err(|_| Failure::Unreadable)?;
        Ok(())
    }
    pub fn get(&self, id: &str) -> Result<Option<Vec<u8>>, Failure> {
        let mut cache = self.cache.lock().map_err(|_| Failure::Unavailable)?;
        let root = self.root()?;
        let _lock = root
            .private_lock("vault.lock")
            .map_err(|_| Failure::Unreadable)?;
        let name = format!("{:x}.json", Sha256::digest(id));
        let Some(bytes) = root
            .read_private_metadata(&name, LIMIT)
            .map_err(|_| Failure::Unreadable)?
        else {
            *cache = None;
            return Ok(None);
        };
        let e: Envelope = serde_json::from_slice(&bytes).map_err(|_| Failure::Corrupt)?;
        if e.version == 2 && e.backend == Backend::HostKey && e.protection_gap {
            *cache = None;
            return if self.plaintext_allowed() {
                Ok(Some(e.payload.into_bytes()))
            } else {
                Err(Failure::Denied)
            };
        }
        if e.version != 1 || e.protection_gap != (e.backend == Backend::HostKey) {
            return Err(Failure::Corrupt);
        }
        let key = self.key(&root, e.backend, false)?;
        // Check actual ciphertext and key on every lookup, even for equal-length replacements with preserved timestamps.
        let signature = Sha256::new()
            .chain_update(&name)
            .chain_update(key)
            .chain_update(&bytes)
            .finalize()
            .into();
        if let Some(hit) = cache
            .as_ref()
            .filter(|h| h.signature == signature && Instant::now() < h.until)
        {
            return Ok(Some(hit.value.clone()));
        }
        *cache = None;
        let value =
            self.cipher
                .open_base64(&key, &format!("v1:{:?}:{name}", e.backend), &e.payload)?;
        *cache = Some(Cached {
            signature,
            until: Instant::now() + Duration::from_secs(300),
            value: value.clone(),
        });
        Ok(Some(value))
    }
}
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::fs::PermissionsExt,
        sync::atomic::{AtomicUsize, Ordering},
    };
    struct Mock(AtomicUsize);
    impl Cipher for Mock {
        fn seal_base64(&self, _: &[u8; 32], _: &str, v: &[u8]) -> Result<String, Failure> {
            Ok(if v == b"first" { "MQ==" } else { "Mg==" }.into())
        }
        fn open_base64(&self, _: &[u8; 32], _: &str, v: &str) -> Result<Vec<u8>, Failure> {
            self.0.fetch_add(1, Ordering::Relaxed);
            match v {
                "MQ==" => Ok(b"first".to_vec()),
                "Mg==" => Ok(b"second".to_vec()),
                _ => Err(Failure::Corrupt),
            }
        }
    }
    #[test]
    fn store_credentials_refresh_runtime_on_rotation() {
        use crate::runtime::{Declaration, Principal, Project, Stage};
        static CIPHER: Mock = Mock(AtomicUsize::new(0));
        let dir = tempfile::tempdir().unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let store = crate::Store::at_settings(dir.path()).unwrap();
        let credentials = std::sync::Arc::new(store.credentials(None, &CIPHER)).runtime();
        for value in ["first", "second"] {
            credentials
                .put(
                    "SERVICE_TOKEN",
                    &crate::ProtectedValue::new(value.as_bytes().to_vec()).unwrap(),
                )
                .unwrap();
            let mut project = Project::default();
            project.secrets.insert(
                "SERVICE_TOKEN".into(),
                Declaration {
                    stage: Stage::Runtime,
                    required: true,
                },
            );
            let ctx = credentials.resolver.assemble(
                project,
                None,
                Principal::Terminal,
                Stage::Runtime,
                std::time::Duration::from_secs(2),
            );
            assert_eq!(ctx.settings.env["SERVICE_TOKEN"], value);
        }
    }
    #[test]
    fn private_key_and_cross_reader_rotation() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let m = Mock(AtomicUsize::new(0));
        let store = crate::Store::at_settings(dir.path()).unwrap();
        let a = store.credentials(None, &m);
        let b = Vault::new(dir.path(), None, &m);
        a.put("id", b"first").unwrap();
        let root = dir.path().join("credentials");
        assert_eq!(
            fs::metadata(root.join("host.key"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        fs::set_permissions(&root, fs::Permissions::from_mode(0o755)).unwrap();
        for _ in 0..2 {
            assert_eq!(a.get("id").unwrap().unwrap(), b"first")
        }
        assert_eq!(
            fs::metadata(&root).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(m.0.load(Ordering::Relaxed), 1);
        b.put("id", b"second").unwrap();
        assert_eq!(a.get("id").unwrap().unwrap(), b"second");
    }

    #[test]
    fn restart_reuses_private_key_and_envelope() {
        let dir = tempfile::tempdir().unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let m = Mock(AtomicUsize::new(0));
        Vault::new(dir.path(), None, &m)
            .put("id", b"first")
            .unwrap();
        let root = dir.path().join("credentials");
        let key = fs::read(root.join("host.key")).unwrap();
        let file = root.join(format!("{:x}.json", Sha256::digest("id")));
        assert_eq!(
            fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let e: Envelope = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
        assert!(e.protection_gap && e.backend.protection_gap());
        assert_eq!(e.payload, "MQ==");
        let reopened = Vault::new(dir.path(), None, &m);
        assert_eq!(reopened.get("id").unwrap().unwrap(), b"first");
        assert_eq!(fs::read(root.join("host.key")).unwrap(), key);
        assert!(Backend::SecretService.warning(true).is_none());
    }

    // SET-REMOTE-PLAINTEXT-CREDENTIAL-FALLBACK
    #[test]
    fn plaintext_requires_opt_in_and_unavailable_sealing() {
        struct Missing;
        impl Cipher for Missing {
            fn seal_base64(&self, _: &[u8; 32], _: &str, _: &[u8]) -> Result<String, Failure> {
                Err(Failure::Unavailable)
            }
            fn open_base64(&self, _: &[u8; 32], _: &str, _: &str) -> Result<Vec<u8>, Failure> {
                Err(Failure::Unavailable)
            }
        }
        let dir = tempfile::tempdir().unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let path = dir.path().join("settings.toml");
        let vault = Vault::new(dir.path(), None, &Missing);
        assert_eq!(vault.put("x", b"sample"), Err(Failure::Unavailable));
        fs::write(
            &path,
            r#"agents.remote.plaintext_credential_fallback="plaintext""#,
        )
        .unwrap();
        vault.put("x", b"sample").unwrap();
        assert_eq!(vault.get("x").unwrap().unwrap(), b"sample");
        fs::write(&path, "").unwrap();
        assert_eq!(vault.get("x"), Err(Failure::Denied));
    }
}
