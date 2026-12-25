#![deny(unsafe_code)]
use std::{
    ffi::OsStr,
    fs::File,
    io,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    ptr::null_mut,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use windows_sys::Win32::{
    Foundation::*,
    Security::{Authorization::*, *},
    Storage::FileSystem::*,
    System::{Pipes::*, Threading::*},
};
fn refused() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "pipe DACL not verified")
}
fn wide(s: &OsStr) -> io::Result<Vec<u16>> {
    let mut v: Vec<_> = s.encode_wide().collect();
    if v.contains(&0) {
        return Err(refused());
    }
    v.push(0);
    Ok(v)
}
struct Allocation(*mut core::ffi::c_void);
impl Drop for Allocation {
    #[specmark::spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "unsafe-gate: release one Windows local allocation returned by a security API (PROP-A10#transport)"
    )]
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // SAFETY: owns exactly one allocation returned by a LocalAlloc-based security API.
        unsafe {
            LocalFree(self.0);
        }
    }
}
struct User {
    storage: Vec<usize>,
}
impl User {
    #[specmark::spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "unsafe-gate: retain aligned length-checked token storage for the SID (PROP-A10#transport)"
    )]
    #[allow(unsafe_code)]
    fn current() -> io::Result<Self> {
        // SAFETY: queried size is capped, storage is pointer-aligned and retained for all SID uses.
        unsafe {
            let mut h = null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut h) == 0 {
                return Err(io::Error::last_os_error());
            }
            let handle = OwnedHandle::from_raw_handle(h);
            let mut size = 0;
            GetTokenInformation(handle.as_raw_handle(), TokenUser, null_mut(), 0, &mut size);
            if size < (size_of::<TOKEN_USER>() as u32) || size > 65536 {
                return Err(refused());
            }
            let mut storage = vec![0usize; (size as usize).div_ceil(size_of::<usize>())];
            if GetTokenInformation(
                handle.as_raw_handle(),
                TokenUser,
                storage.as_mut_ptr().cast(),
                size,
                &mut size,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(Self { storage })
        }
    }
    #[specmark::spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "unsafe-gate: borrow the SID from the live TokenUser buffer (PROP-A10#transport)"
    )]
    #[allow(unsafe_code)]
    fn sid(&self) -> PSID {
        // SAFETY: GetTokenInformation initialized TOKEN_USER in this live allocation.
        unsafe { (*self.storage.as_ptr().cast::<TOKEN_USER>()).User.Sid }
    }
    #[specmark::spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "unsafe-gate: convert owned Windows SID and security descriptor allocations (PROP-A10#transport)"
    )]
    #[allow(unsafe_code)]
    fn descriptor(&self) -> io::Result<Allocation> {
        // SAFETY: both conversions return owned, NUL-terminated/length-checked Windows allocations.
        unsafe {
            let mut text = null_mut();
            if ConvertSidToStringSidW(self.sid(), &mut text) == 0 {
                return Err(io::Error::last_os_error());
            }
            let _sid = Allocation(text.cast());
            let mut n = 0;
            while *text.add(n) != 0 {
                n += 1
            }
            let sid =
                String::from_utf16(std::slice::from_raw_parts(text, n)).map_err(|_| refused())?;
            let sddl = wide(OsStr::new(&format!("D:P(A;;GA;;;{sid})")))?;
            let mut sd = null_mut();
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                null_mut(),
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(Allocation(sd))
        }
    }
}
pub struct Listener {
    pub endpoint: std::path::PathBuf,
    pipe: File,
    stopped: Arc<AtomicBool>,
}
impl Listener {
    pub fn bind(root: &std::path::Path, id: &str) -> io::Result<Self> {
        Self::bind_with(root, id, super::MuxPaths::DEFAULT)
    }
    pub fn bind_with(
        root: &std::path::Path,
        id: &str,
        paths: super::MuxPaths<'_>,
    ) -> io::Result<Self> {
        crate::private(root)?;
        let endpoint = std::path::PathBuf::from(format!(
            r"\\.\pipe\{}{}-{}",
            paths.pipe_prefix,
            std::process::id(),
            super::suffix(id)
        ));
        let pipe = create(&endpoint, true)?;
        Ok(Self {
            endpoint,
            pipe,
            stopped: Arc::default(),
        })
    }
    /// Capture before moving the listener to its accept thread.
    pub fn shutdown_handle(&self) -> impl Fn() -> io::Result<()> + Send + Sync + use<> {
        let endpoint = self.endpoint.clone();
        let stopped = self.stopped.clone();
        move || {
            stopped.store(true, Ordering::SeqCst);
            // A busy instance already has a client, so accept will wake anyway.
            match File::options().read(true).write(true).open(&endpoint) {
                Ok(_) => Ok(()),
                Err(e)
                    if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32)
                        || e.kind() == io::ErrorKind::NotFound =>
                {
                    Ok(())
                }
                Err(e) => Err(e),
            }
        }
    }
    #[specmark::spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "unsafe-gate: synchronous connection on owned pipe handle"
    )]
    #[allow(unsafe_code)]
    pub fn accept(&mut self) -> io::Result<File> {
        if self.stopped.load(Ordering::SeqCst) {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        // SAFETY: synchronous pipe handle remains owned for the duration of the call.
        if unsafe { ConnectNamedPipe(self.pipe.as_raw_handle(), null_mut()) } == 0 {
            let e = io::Error::last_os_error();
            if !self.stopped.load(Ordering::SeqCst)
                && e.raw_os_error() != Some(ERROR_PIPE_CONNECTED as i32)
            {
                return Err(e);
            }
        }
        if self.stopped.load(Ordering::SeqCst) {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        let next = create(&self.endpoint, false)?;
        Ok(std::mem::replace(&mut self.pipe, next))
    }
    pub fn connect(path: &std::path::Path) -> io::Result<File> {
        Self::connect_with(path, super::MuxPaths::DEFAULT)
    }
    pub fn connect_with(path: &std::path::Path, paths: super::MuxPaths<'_>) -> io::Result<File> {
        let s = path
            .to_str()
            .and_then(|s| {
                s.strip_prefix(r"\\.\pipe\")
                    .and_then(|s| s.strip_prefix(paths.pipe_prefix))
            })
            .ok_or_else(refused)?;
        if !s
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err(refused());
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
        loop {
            match File::options().read(true).write(true).open(path) {
                Ok(f) => return Ok(f),
                Err(e)
                    if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32)
                        && std::time::Instant::now() < deadline =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                Err(e) => return Err(e),
            }
        }
    }
}

fn quote_arg(arg: &str) -> String {
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in arg.chars() {
        if c == '\\' {
            slashes += 1;
            continue;
        }
        out.push_str(&"\\".repeat(if c == '"' { slashes * 2 + 1 } else { slashes }));
        slashes = 0;
        out.push(c);
    }
    out.push_str(&"\\".repeat(slashes * 2));
    out.push('"');
    out
}

/// Spawn a detached background process without inheriting caller pipe handles.
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "unsafe-gate: invoke CreateProcessW with bInheritHandles=FALSE so daemon does not pin caller stdio pipes"
)]
#[allow(unsafe_code)]
pub fn spawn_detached(exe: &std::path::Path, args: &[&OsStr]) -> io::Result<u32> {
    let app = wide(exe.as_os_str())?;
    let line = std::iter::once(exe.as_os_str())
        .chain(args.iter().copied())
        .map(|a| quote_arg(&a.to_string_lossy()))
        .collect::<Vec<_>>()
        .join(" ");
    let mut cmdline = wide(OsStr::new(&line))?;
    let mut si = STARTUPINFOW::default();
    si.cb = size_of_val(&si) as u32;
    si.dwFlags = STARTF_USESTDHANDLES;
    let mut pi = PROCESS_INFORMATION::default();
    // SAFETY: NUL-terminated UTF-16 buffers outlive CreateProcessW; returned handles are closed immediately.
    unsafe {
        if CreateProcessW(
            app.as_ptr(),
            cmdline.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS | CREATE_NO_WINDOW,
            std::ptr::null(),
            std::ptr::null(),
            &si,
            &mut pi,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
        Ok(pi.dwProcessId)
    }
}
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "unsafe-gate: install protected owner DACL during pipe creation"
)]
#[allow(unsafe_code)]
fn create(path: &std::path::Path, first: bool) -> io::Result<File> {
    let name = wide(path.as_os_str())?;
    let sd = User::current()?.descriptor()?;
    let sa = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0,
        bInheritHandle: 0,
    };
    // SAFETY: both name and descriptor outlive creation; transfer the new handle once.
    unsafe {
        let h = CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_DUPLEX
                | if first {
                    FILE_FLAG_FIRST_PIPE_INSTANCE
                } else {
                    0
                },
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            65536,
            65536,
            30000,
            &sa,
        );
        if h == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(File::from_raw_handle(h))
    }
}

#[test]
fn shutdown_interrupts_accept() {
    use std::{sync::mpsc, thread, time::Duration};
    let root = tempfile::tempdir().unwrap();
    let mut listener = Listener::bind(root.path(), "shutdown-test").unwrap();
    let shutdown = listener.shutdown_handle();
    let (tx, rx) = mpsc::channel();
    let worker = thread::spawn(move || {
        tx.send(listener.accept().unwrap_err().kind()).unwrap();
    });
    thread::sleep(Duration::from_millis(50));
    shutdown().unwrap();
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(2)).unwrap(),
        io::ErrorKind::ConnectionAborted
    );
    worker.join().unwrap();
}
