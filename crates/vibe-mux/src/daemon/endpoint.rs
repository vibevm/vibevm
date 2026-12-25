#![deny(unsafe_code)]
use super::{
    history::{private, publish},
    transport::{hello, line},
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, BufReader, Write},
    os::unix::{
        fs::{MetadataExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    time::Duration,
};
fn socket_dir(root: &Path) -> io::Result<PathBuf> {
    if !root.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    private(root)?;
    if root.as_os_str().len() < 85 {
        return Ok(root.into());
    }
    let uid = nix::unistd::geteuid().as_raw();
    let base = PathBuf::from(format!("/tmp/.vibe-daemon-{uid}"));
    private(&base)?;
    let hash = format!("{:x}", Sha256::digest(root.as_os_str().as_encoded_bytes()));
    let dir = base.join(&hash[..12]);
    private(&dir)?;
    Ok(dir)
}
use crate::{MuxPaths, nonce};
pub struct Endpoint {
    pub service_identity: String,
    listener: UnixListener,
    path: PathBuf,
    root: PathBuf,
    inode: u64,
    token: String,
}
impl Endpoint {
    pub(super) fn nonblocking(&self) -> io::Result<()> {
        self.listener.set_nonblocking(true)
    }
    pub fn bind(root: &Path) -> io::Result<Self> {
        Self::bind_with(root, MuxPaths::DEFAULT)
    }
    pub fn bind_with(root: &Path, paths: MuxPaths<'_>) -> io::Result<Self> {
        let dir = socket_dir(root)?;
        let path = dir.join(paths.socket_filename);
        let service_identity = nonce()?;
        let token = nonce()?;
        let tmp = dir.join(&token[..12]);
        let listener = UnixListener::bind(&tmp)?;
        let result = (|| {
            fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
            let inode = tmp.metadata()?.ino();
            fs::hard_link(&tmp, &path)?;
            Ok::<_, io::Error>(inode)
        })();
        let _ = fs::remove_file(tmp);
        let endpoint = Self {
            listener,
            path,
            root: root.into(),
            inode: result?,
            service_identity,
            token,
        };
        publish(root, "pid", std::process::id().to_string().as_bytes())?;
        publish(root, "token", endpoint.token.as_bytes())?;
        Ok(endpoint)
    }
    pub fn owned(&self) -> bool {
        self.path
            .symlink_metadata()
            .is_ok_and(|m| m.ino() == self.inode)
    }
    pub fn accept(
        &self,
        known: impl FnOnce(&str) -> bool,
    ) -> io::Result<(String, String, bool, BufReader<UnixStream>)> {
        let (stream, _) = self.listener.accept()?;
        let mut r = bounded(stream)?;
        let msg = line(&mut r, 8192)?;
        let result = hello(&msg, &self.token, known);
        let response = match result {
            Ok((_, _, binary)) => {
                json!({"type":"hello","ok":true,"service_identity":self.service_identity,"frame_mode":if binary{"vibe-frames-v1"}else{"ndjson"}})
            }
            Err(e) => json!({"type":"hello","ok":false,"error":e}),
        };
        writeln!(r.get_mut(), "{response}")?;
        let (id, role, binary) = result.map_err(|_| io::ErrorKind::PermissionDenied)?;
        Ok((id.into(), role.into(), binary, r))
    }
    pub fn probe(root: &Path) -> io::Result<bool> {
        Self::probe_with(root, MuxPaths::DEFAULT)
    }
    pub fn probe_with(root: &Path, paths: MuxPaths<'_>) -> io::Result<bool> {
        let path = socket_dir(root)?.join(paths.socket_filename);
        let file = root.join("token");
        let meta = file.symlink_metadata()?;
        if !meta.is_file()
            || meta.len() != 64
            || meta.uid() != nix::unistd::geteuid().as_raw()
            || meta.mode() & 0o077 != 0
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let token = fs::read_to_string(file)?;
        let mut client = bounded(UnixStream::connect(path)?)?;
        let msg =
            json!({"type":"hello","version":1,"role":"control","token":token,"clientId":nonce()?});
        writeln!(client.get_mut(), "{msg}")?;
        Ok(line(&mut client, 8192)?["ok"] == true)
    }
}
fn bounded(stream: UnixStream) -> io::Result<BufReader<UnixStream>> {
    let timeout = Some(Duration::from_secs(3));
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(timeout)?;
    stream.set_write_timeout(timeout)?;
    Ok(BufReader::new(stream))
}
impl Drop for Endpoint {
    fn drop(&mut self) {
        if self.owned()
            && fs::read_to_string(self.root.join("token")).is_ok_and(|t| t == self.token)
        {
            let _ = fs::remove_file(self.root.join("token"));
            let _ = fs::remove_file(self.root.join("pid"));
            let _ = fs::remove_file(&self.path);
        }
    }
}
#[test]
fn publication() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("private");
    let endpoint = Endpoint::bind(&root).unwrap();
    assert!(Endpoint::bind(&root).is_err());
    std::thread::scope(|s| {
        let probe = s.spawn(|| Endpoint::probe(&root));
        let (_, role, _, _) = endpoint.accept(|_| false).unwrap();
        assert_eq!(role, "control");
        assert!(probe.join().unwrap().unwrap())
    });
    drop(endpoint);
    assert!(!root.join("token").exists())
}
