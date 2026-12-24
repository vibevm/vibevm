#![deny(unsafe_code)]
use serde_json::Value;
use std::io::{self, BufRead, Read, Write};
pub const MAX: usize = 1048576;
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct MuxPaths<'a> {
    pub state_socket_prefix: &'a str,
}
impl<'a> MuxPaths<'a> {
    pub const DEFAULT: Self = Self {
        state_socket_prefix: "vibe-state-",
    };
    pub fn state_socket_name(self, pid: u32, tag: &str) -> String {
        format!("{}{pid}-{tag}.sock", self.state_socket_prefix)
    }
    pub fn parse_state_socket_name<'b>(self, name: &'b str) -> Option<(&'b str, &'b str)> {
        name.strip_prefix(self.state_socket_prefix)?
            .strip_suffix(".sock")?
            .split_once('-')
    }
}
#[derive(Copy, Clone)]
pub enum Framing {
    Length,
    Lines,
}
impl Framing {
    pub fn send(self, mut out: impl Write, value: &Value) -> io::Result<()> {
        let bytes = serde_json::to_vec(value)?;
        if bytes.len() > MAX {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid_argument: requestSent=false mutations_committed=false",
            ));
        }
        if matches!(self, Self::Length) {
            out.write_all(&(bytes.len() as u32).to_le_bytes())?;
        }
        out.write_all(&bytes)?;
        if matches!(self, Self::Lines) {
            out.write_all(b"\n")?
        }
        out.flush()
    }
    pub fn receive(self, mut input: impl BufRead) -> io::Result<Value> {
        let large = || io::Error::new(io::ErrorKind::InvalidData, "request_too_large");
        let mut bytes = vec![];
        match self {
            Self::Length => {
                let mut header = [0; 4];
                input.read_exact(&mut header)?;
                let len = u32::from_le_bytes(header) as usize;
                if len > MAX {
                    return Err(large());
                }
                bytes.resize(len, 0);
                input.read_exact(&mut bytes)?;
            }
            Self::Lines => loop {
                bytes.clear();
                input
                    .by_ref()
                    .take(MAX as u64 + 1)
                    .read_until(b'\n', &mut bytes)?;
                if bytes.pop() != Some(b'\n') {
                    return Err(if bytes.len() >= MAX {
                        large()
                    } else {
                        io::ErrorKind::UnexpectedEof.into()
                    });
                }
                if !bytes.iter().all(u8::is_ascii_whitespace) {
                    break;
                }
            },
        }
        Ok(serde_json::from_slice(&bytes)?)
    }
}
fn suffix(id: &str) -> String {
    let s: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .take(4)
        .collect();
    if s.is_empty() { "rt".into() } else { s }
}
#[cfg(unix)]
mod unix {
    use super::*;
    use crate::state_api::private;
    use std::{
        fs,
        os::unix::{
            fs::{FileTypeExt, MetadataExt, PermissionsExt},
            net::{UnixListener, UnixStream},
        },
        path::{Path, PathBuf},
        time::Duration,
    };
    fn verified(s: UnixStream) -> io::Result<UnixStream> {
        #[cfg(any(target_os = "linux", target_os = "android"))]
        let uid = peer::sys::socket::getsockopt(&s, peer::sys::socket::sockopt::PeerCredentials)
            .map_err(io::Error::from)?
            .uid();
        #[cfg(any(
            target_os = "macos",
            target_os = "freebsd",
            target_os = "openbsd",
            target_os = "netbsd",
            target_os = "dragonfly",
            target_os = "ios"
        ))]
        let uid = peer::unistd::getpeereid(&s)
            .map_err(io::Error::from)?
            .0
            .as_raw();
        #[cfg(not(any(
            target_os = "linux",
            target_os = "android",
            target_os = "macos",
            target_os = "freebsd",
            target_os = "openbsd",
            target_os = "netbsd",
            target_os = "dragonfly",
            target_os = "ios"
        )))]
        let uid = u32::MAX;
        if uid != nix::unistd::geteuid().as_raw() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        s.set_read_timeout(Some(Duration::from_secs(30)))?;
        s.set_write_timeout(Some(Duration::from_secs(30)))?;
        Ok(s)
    }
    pub struct Listener {
        inner: UnixListener,
        pub endpoint: PathBuf,
        inode: u64,
    }
    impl Listener {
        pub fn bind(root: &Path, id: &str) -> io::Result<Self> {
            Self::bind_with(root, id, super::MuxPaths::DEFAULT)
        }
        pub fn bind_with(root: &Path, id: &str, paths: super::MuxPaths<'_>) -> io::Result<Self> {
            let name = paths.state_socket_name(std::process::id(), &suffix(id));
            let uid = nix::unistd::geteuid().as_raw();
            let dir = if root.join(&name).as_os_str().len() >= 103 {
                PathBuf::from(format!("/tmp/vibe-{uid}"))
            } else {
                root.into()
            };
            private(&dir)?;
            for e in fs::read_dir(&dir)? {
                let e = e?;
                let n = e.file_name();
                let Some((pid, tag)) = n.to_str().and_then(|s| paths.parse_state_socket_name(s))
                else {
                    continue;
                };
                if tag.is_empty() || suffix(tag) != tag {
                    continue;
                }
                let Ok(pid) = pid.parse::<i32>() else {
                    continue;
                };
                if pid > 0
                    && pid as u32 != std::process::id()
                    && e.file_type()?.is_socket()
                    && e.metadata()?.uid() == uid
                    && nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None)
                        == Err(nix::errno::Errno::ESRCH)
                {
                    fs::remove_file(e.path())?
                }
            }
            let endpoint = dir.join(name);
            if let Ok(m) = endpoint.symlink_metadata()
                && m.file_type().is_socket()
                && m.uid() == uid
                && matches!(UnixStream::connect(&endpoint),Err(e)if e.kind()==io::ErrorKind::ConnectionRefused)
            {
                fs::remove_file(&endpoint)?;
            }
            let inner = UnixListener::bind(&endpoint)?;
            let inode = endpoint.symlink_metadata()?.ino();
            let listener = Self {
                inner,
                endpoint,
                inode,
            };
            fs::set_permissions(&listener.endpoint, fs::Permissions::from_mode(0o600))?;
            Ok(listener)
        }
        pub fn accept(&self) -> io::Result<UnixStream> {
            verified(self.inner.accept()?.0)
        }
        pub fn connect(path: &Path) -> io::Result<UnixStream> {
            private(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
            let m = path.symlink_metadata()?;
            if !m.file_type().is_socket()
                || m.mode() & 0o077 != 0
                || m.uid() != nix::unistd::geteuid().as_raw()
            {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            verified(UnixStream::connect(path)?)
        }
    }
    impl Drop for Listener {
        fn drop(&mut self) {
            if self
                .endpoint
                .symlink_metadata()
                .is_ok_and(|m| m.ino() == self.inode)
            {
                let _ = fs::remove_file(&self.endpoint);
            }
        }
    }
    #[test]
    fn local() -> io::Result<()> {
        let d = tempfile::tempdir()?;
        let l = Listener::bind(&d.path().join("s"), "abc")?;
        let stream = Listener::connect(&l.endpoint)?;
        let mut r = io::BufReader::new(l.accept()?);
        Framing::Length.send(stream, &Value::Bool(true))?;
        assert_eq!(Framing::Length.receive(&mut r)?, true);
        Ok(())
    }
}
#[cfg(unix)]
pub use unix::Listener;
#[cfg(windows)]
mod pipe;
#[cfg(windows)]
pub use pipe::Listener;
#[derive(Clone, Copy)]
pub enum Pool {
    Short,
    Wait,
    Ask,
    Browser,
    AgentWait,
}
#[derive(Default)]
pub struct Limits(std::sync::Mutex<[usize; 5]>);
pub struct Permit<'a>(&'a Limits, usize);
impl Drop for Permit<'_> {
    fn drop(&mut self) {
        self.0.0.lock().unwrap()[self.1] -= 1
    }
}
impl Limits {
    pub fn acquire(&self, p: Pool) -> Result<Permit<'_>, super::rpc::Code> {
        let mut a = self.0.lock().unwrap();
        let i = p as usize;
        a[i] += 1;
        if a[4] > 16
            || a[..4].iter().sum::<usize>() > 32
            || a[1..4].iter().sum::<usize>() > 16
            || a[2] > 8
            || a[3] > 8
            || a[2] + a[3] > 12
        {
            a[i] -= 1;
            return Err("host_overloaded");
        }
        Ok(Permit(self, i))
    }
}
#[test]
fn mux_paths_state_socket_uses_vibevm_prefix() {
    let name = MuxPaths::DEFAULT.state_socket_name(42, "local");
    assert_eq!(name, "vibe-state-42-local.sock");
    assert_eq!(
        MuxPaths::DEFAULT.parse_state_socket_name(&name),
        Some(("42", "local"))
    );
    assert!(
        MuxPaths::DEFAULT
            .parse_state_socket_name("o-42-local.sock")
            .is_none()
    );
}
