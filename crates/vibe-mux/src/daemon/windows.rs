#![deny(unsafe_code)]
use super::{Session, TermSize};
use crate::term::Terminal;
use std::{
    collections::BTreeMap,
    ffi::OsString,
    io::{self, Read, Write},
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    ptr::{null, null_mut},
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
};
use windows_sys::Win32::{
    Foundation::*,
    System::{Console::*, JobObjects::*, Threading::*},
};
fn check(ok: i32) -> io::Result<()> {
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
fn dims(c: u16, r: u16) -> io::Result<COORD> {
    if !(2..=4096).contains(&c) || !(1..=4096).contains(&r) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(COORD {
        X: c as i16,
        Y: r as i16,
    })
}
struct Console(HPCON);
impl Drop for Console {
    #[specmark::spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "unsafe-gate: close the unique pseudoconsole while its drain thread is live"
    )]
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        unsafe { ClosePseudoConsole(self.0) }
    }
}
const SCRUBBED_ENV: [&str; 9] = [
    "VIBE_TERMINAL_HOST_BIN",
    "VIBE_APP_RESOURCES_PATH",
    "NO_COLOR",
    "APPIMAGE",
    "APPDIR",
    "ARGV0",
    "OWD",
    "APPIMAGE_LIBRARY_PATH",
    "__COMPAT_LAYER",
];

fn encode_env_block(vars: &BTreeMap<String, String>, inherit: bool) -> io::Result<Vec<u16>> {
    if vars
        .iter()
        .any(|(k, v)| k.is_empty() || k.contains(['=', '\0']) || v.contains('\0'))
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let scrubbed = |name: &str| {
        name.to_ascii_uppercase().starts_with("VIBE_")
            || SCRUBBED_ENV.iter().any(|s| name.eq_ignore_ascii_case(s))
    };
    let mut entries: Vec<(OsString, OsString)> = std::env::vars_os()
        .filter(|(k, v)| {
            let key = k.to_string_lossy();
            inherit
                && !key.is_empty()
                && !key.contains('=')
                && !k.encode_wide().any(|u| u == 0)
                && !v.encode_wide().any(|u| u == 0)
                && !scrubbed(&key)
                && !vars.keys().any(|name| key.eq_ignore_ascii_case(name))
        })
        .chain(vars.iter().map(|(k, v)| (k.into(), v.into())))
        .collect();
    entries.sort_by_cached_key(|(k, _)| {
        k.to_string_lossy()
            .to_uppercase()
            .encode_utf16()
            .collect::<Vec<u16>>()
    });
    let mut block = Vec::new();
    for (k, v) in entries {
        block.extend(k.encode_wide());
        block.push(u16::from(b'='));
        block.extend(v.encode_wide());
        block.push(0);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    Ok(block)
}

pub struct Pty {
    pid: u32,
    exit_code: Option<u32>,
    last_size: TermSize,
    process: OwnedHandle,
    job: Option<OwnedHandle>,
    console: Option<Console>,
    input: std::io::PipeWriter,
    reader: Option<JoinHandle<io::Result<()>>>,
    terminal: Arc<Mutex<Terminal>>,
}
impl Pty {
    /// Absolute native executable and an already quoted Windows command line including argv[0].
    pub fn spawn(exe: &Path, line: &str, cols: u16, rows: u16, limit: usize) -> io::Result<Self> {
        Self::spawn_in_dir(exe, line, cols, rows, limit, None)
    }
    pub fn spawn_in_dir(
        exe: &Path,
        line: &str,
        cols: u16,
        rows: u16,
        limit: usize,
        cwd: Option<&Path>,
    ) -> io::Result<Self> {
        Self::configured(exe, line, cols, rows, limit, cwd, Default::default(), None)
    }
    pub fn configured(
        exe: &Path,
        line: &str,
        cols: u16,
        rows: u16,
        limit: usize,
        cwd: Option<&Path>,
        config: crate::term::TerminalConfig,
        context: Option<super::spawn::PaneContext>,
    ) -> io::Result<Self> {
        let vars = context.map(|ctx| ctx.environment());
        Self::configured_with_env(exe, line, cols, rows, limit, cwd, config, vars.as_ref())
    }
    pub fn configured_with_env(
        exe: &Path,
        line: &str,
        cols: u16,
        rows: u16,
        limit: usize,
        cwd: Option<&Path>,
        config: crate::term::TerminalConfig,
        env: Option<&BTreeMap<String, String>>,
    ) -> io::Result<Self> {
        Self::configured_environment(exe, line, cols, rows, limit, cwd, config, env, true)
    }
    /// A complete environment from a launch policy must not inherit ambient variables.
    #[specmark::spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "unsafe-gate: create a suspended native process and contain it before resuming the primary thread"
    )]
    #[allow(unsafe_code)]
    pub fn configured_environment(
        exe: &Path,
        line: &str,
        cols: u16,
        rows: u16,
        limit: usize,
        cwd: Option<&Path>,
        config: crate::term::TerminalConfig,
        env: Option<&BTreeMap<String, String>>,
        inherit: bool,
    ) -> io::Result<Self> {
        if !exe.is_absolute()
            || !exe
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("exe"))
            || line.contains('\0')
            || exe.as_os_str().encode_wide().any(|u| u == 0)
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let cwd = cwd.map(|path| {
            path.as_os_str()
                .encode_wide()
                .chain([0])
                .collect::<Vec<_>>()
        });
        if cwd.as_ref().is_some_and(|s| s[..s.len() - 1].contains(&0)) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let environment = match env {
            Some(vars) => Some(encode_env_block(vars, inherit)?),
            None if inherit => None,
            None => Some(vec![0, 0]),
        };
        let app: Vec<_> = exe.as_os_str().encode_wide().chain([0]).collect();
        let mut command: Vec<_> = line.encode_utf16().chain([0]).collect();
        let (read, input) = io::pipe()?;
        let (mut output, write) = io::pipe()?;
        let mut handle = 0;
        // SAFETY: handles remain owned until each call returns. Attribute storage is pointer-aligned and outlives startup.
        unsafe {
            let hr = CreatePseudoConsole(
                dims(cols, rows)?,
                read.as_raw_handle(),
                write.as_raw_handle(),
                0,
                &mut handle,
            );
            if hr < 0 {
                return Err(io::Error::from_raw_os_error(hr));
            }
        }
        let console = Console(handle);
        drop(read);
        drop(write);
        let terminal = Arc::new(Mutex::new(Terminal::configured(
            cols.into(),
            rows.into(),
            limit,
            config,
        )));
        let screen = terminal.clone();
        let mut reply = input.try_clone()?;
        let reader = thread::Builder::new().spawn(move || {
            let mut buf = [0; 8192];
            loop {
                let n = output.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                let bytes = screen
                    .lock()
                    .map_err(|_| io::ErrorKind::Other)?
                    .feed_host(&buf[..n]);
                if !bytes.is_empty() {
                    let _ = reply.write_all(&bytes);
                }
            }
            Ok(())
        })?;
        unsafe {
            let raw = CreateJobObjectW(null(), null());
            if raw.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = OwnedHandle::from_raw_handle(raw);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            check(SetInformationJobObject(
                raw,
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of_val(&limits) as u32,
            ))?;
            let mut bytes = 0;
            InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut bytes);
            let mut buf = vec![0usize; bytes.div_ceil(size_of::<usize>())];
            let attrs = buf.as_mut_ptr().cast();
            check(InitializeProcThreadAttributeList(attrs, 1, 0, &mut bytes))?;
            let mut startup = STARTUPINFOEXW::default();
            startup.StartupInfo.cb = size_of_val(&startup) as u32;
            startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
            startup.lpAttributeList = attrs;
            let mut pi = PROCESS_INFORMATION::default();
            let result = check(UpdateProcThreadAttribute(
                attrs,
                0,
                PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
                handle as *const _,
                size_of::<HPCON>(),
                null_mut(),
                null(),
            ))
            .and_then(|_| {
                check(CreateProcessW(
                    app.as_ptr(),
                    command.as_mut_ptr(),
                    null(),
                    null(),
                    0,
                    EXTENDED_STARTUPINFO_PRESENT | CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT,
                    environment.as_ref().map_or(null(), |b| b.as_ptr().cast()),
                    cwd.as_ref().map_or(null(), |s| s.as_ptr()),
                    &startup.StartupInfo,
                    &mut pi,
                ))
            });
            DeleteProcThreadAttributeList(attrs);
            result?;
            let process = OwnedHandle::from_raw_handle(pi.hProcess);
            let _thread = OwnedHandle::from_raw_handle(pi.hThread);
            if AssignProcessToJobObject(raw, pi.hProcess) == 0
                || ResumeThread(pi.hThread) == u32::MAX
            {
                let e = io::Error::last_os_error();
                TerminateProcess(pi.hProcess, 1);
                return Err(e);
            }
            Ok(Self {
                pid: pi.dwProcessId,
                exit_code: None,
                last_size: TermSize::cells(cols, rows),
                process,
                job: Some(job),
                console: Some(console),
                reader: Some(reader),
                input,
                terminal,
            })
        }
    }
    pub fn pid(&self) -> u32 {
        self.pid
    }
    pub fn foreground(&self) -> io::Result<Option<String>> {
        if self.status(0)?.is_some() {
            return Ok(None);
        }
        super::observe::process_name(self.pid).map(Some)
    }
    pub fn try_wait(&mut self) -> io::Result<Option<u32>> {
        if let Some(code) = self.exit_code {
            return Ok(Some(code));
        }
        let code = self.status(0)?;
        self.exit_code = code;
        Ok(code)
    }
    #[specmark::spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "unsafe-gate: observe the owned process handle independently of pipe EOF"
    )]
    #[allow(unsafe_code)]
    fn status(&self, timeout: u32) -> io::Result<Option<u32>> {
        let p = self.process.as_raw_handle();
        unsafe {
            match WaitForSingleObject(p, timeout) {
                WAIT_OBJECT_0 => {
                    let mut code = 0;
                    check(GetExitCodeProcess(p, &mut code))?;
                    Ok(Some(code))
                }
                WAIT_TIMEOUT => Ok(None),
                _ => Err(io::Error::last_os_error()),
            }
        }
    }
    pub fn wait(&mut self) -> io::Result<u32> {
        let code = match self.exit_code {
            Some(code) => code,
            None => {
                let code = self.status(INFINITE)?.ok_or(io::ErrorKind::TimedOut)?;
                self.exit_code = Some(code);
                code
            }
        };
        self.finish()?;
        Ok(code)
    }
    pub fn stop(&mut self) -> io::Result<u32> {
        if self.try_wait()?.is_none() {
            drop(self.job.take());
        }
        self.wait()
    }
    fn finish(&mut self) -> io::Result<()> {
        drop(self.job.take());
        drop(self.console.take());
        if let Some(reader) = self.reader.take() {
            reader.join().map_err(|_| io::ErrorKind::Other)??
        }
        Ok(())
    }
}
impl Drop for Pty {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}
impl Session for Pty {
    fn foreground(&self) -> io::Result<Option<String>> {
        self.foreground()
    }
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.input.write(data)
    }
    fn exited(&mut self) -> io::Result<bool> {
        Ok(self.try_wait()?.is_some())
    }
    fn screen(&self) -> Arc<Mutex<Terminal>> {
        self.terminal.clone()
    }
    fn resize(&mut self, c: u16, r: u16) -> io::Result<()> {
        self.resize_size(TermSize::cells(c, r))
    }
    #[specmark::spec(
        deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
        reason = "unsafe-gate: resize the exclusively borrowed pseudoconsole"
    )]
    #[allow(unsafe_code)]
    fn resize_size(&mut self, size: TermSize) -> io::Result<()> {
        if self.last_size == size {
            return Ok(());
        }
        let console = self.console.as_ref().ok_or(io::ErrorKind::BrokenPipe)?;
        let (c, r) = (size.cols, size.rows);
        if (c, r) != (self.last_size.cols, self.last_size.rows) {
            let hr = unsafe { ResizePseudoConsole(console.0, dims(c, r)?) };
            if hr < 0 {
                return Err(io::Error::from_raw_os_error(hr));
            }
        }
        self.terminal
            .lock()
            .map_err(|_| io::ErrorKind::Other)?
            .resize_size(size, true);
        self.last_size = size;
        Ok(())
    }
}

#[test]
fn explicit_environment_does_not_inherit_ambient_variables() {
    let vars = BTreeMap::from([("VIBE_AGENT_LAUNCH_TOKEN".into(), "fresh".into())]);
    let block = encode_env_block(&vars, false).unwrap();
    assert_eq!(
        String::from_utf16(&block).unwrap(),
        "VIBE_AGENT_LAUNCH_TOKEN=fresh\0\0"
    );
    assert_eq!(encode_env_block(&BTreeMap::new(), false).unwrap(), [0, 0]);
}
