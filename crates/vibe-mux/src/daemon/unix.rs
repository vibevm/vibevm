#![deny(unsafe_code)]
use super::{Session, TermSize};
use crate::term::Terminal;
use nix::{
    fcntl::{FcntlArg, FdFlag, OFlag, fcntl},
    libc,
    poll::{PollFd, PollFlags, PollTimeout, poll},
    pty::{Winsize, openpty},
    sys::signal::{Signal, killpg},
    unistd::{Pid, tcgetpgrp},
};
use std::{
    fs::File,
    io::{self, Read, Write},
    os::{
        fd::{AsFd, AsRawFd},
        unix::process::CommandExt,
    },
    process::{Child, Command, ExitStatus},
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
fn winsize(size: TermSize) -> io::Result<Winsize> {
    let TermSize {
        cols,
        rows,
        xpixel,
        ypixel,
    } = size;
    if !(2..=4096).contains(&cols) || !(1..=4096).contains(&rows) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(Winsize {
        ws_row: rows,
        ws_col: cols,
        ws_xpixel: xpixel,
        ws_ypixel: ypixel,
    })
}
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "unsafe-gate: establish a controlling terminal using only async signal safe calls before exec"
)]
#[allow(unsafe_code)]
fn session(cmd: &mut Command) {
    // SAFETY: fd zero is the duplicated slave. No locks, allocations or borrowed state in child.
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY.into(), 0) < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
}
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "unsafe-gate: set terminal dimensions through a live master descriptor"
)]
#[allow(unsafe_code)]
fn resize(file: &File, w: Winsize) -> io::Result<()> {
    // SAFETY: ioctl borrows the initialized dimensions only for this call.
    if unsafe { libc::ioctl(file.as_raw_fd(), libc::TIOCSWINSZ.into(), &w) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
pub enum ChildHandle {
    Direct(Child),
    Adopted { pid: u32, started_ticks: u64 },
}
impl ChildHandle {
    fn direct(&mut self) -> io::Result<&mut Child> {
        match self {
            Self::Direct(c) => Ok(c),
            Self::Adopted { .. } => Err(io::ErrorKind::Unsupported.into()),
        }
    }
}
pub struct Pty {
    last_size: TermSize,
    master: File,
    sink: Option<super::record::Sink>,
    child: ChildHandle,
    pub terminal: Arc<Mutex<Terminal>>,
    wake: Option<io::PipeWriter>,
    reader: Option<JoinHandle<io::Result<()>>>,
}
impl Pty {
    pub fn spawn(cmd: Command, cols: u16, rows: u16, limit: usize) -> io::Result<Self> {
        Self::recorded(cmd, cols, rows, limit, None)
    }
    pub fn recorded(
        cmd: Command,
        cols: u16,
        rows: u16,
        limit: usize,
        sink: Option<super::record::Sink>,
    ) -> io::Result<Self> {
        Self::configured(cmd, cols, rows, limit, sink, Default::default())
    }
    pub fn configured(
        mut cmd: Command,
        cols: u16,
        rows: u16,
        limit: usize,
        sink: Option<super::record::Sink>,
        config: crate::term::TerminalConfig,
    ) -> io::Result<Self> {
        let output = sink.clone();
        let pair = openpty(Some(&winsize(TermSize::cells(cols, rows))?), None)?;
        for fd in [&pair.master, &pair.slave] {
            fcntl(fd, FcntlArg::F_SETFD(FdFlag::FD_CLOEXEC))?;
        }
        fcntl(&pair.master, FcntlArg::F_SETFL(OFlag::O_NONBLOCK))?;
        let master = File::from(pair.master);
        let mut stream = master.try_clone()?;
        cmd.stdin(pair.slave.try_clone()?)
            .stdout(pair.slave.try_clone()?)
            .stderr(pair.slave);
        let (shutdown, wake) = io::pipe()?;
        session(&mut cmd);
        let mut child = cmd.spawn()?;
        drop(cmd);
        let terminal = Arc::new(Mutex::new(Terminal::configured(
            cols.into(),
            rows.into(),
            limit,
            config,
        )));
        let grid = terminal.clone();
        let reader = thread::Builder::new().spawn(move || {
            let mut buf = [0; 8192];
            let mut deadline: Option<Instant> = None;
            let mut idle = Instant::now();
            let mut pending = Vec::new();
            loop {
                let mut events = PollFlags::POLLIN;
                if !pending.is_empty() {
                    events |= PollFlags::POLLOUT;
                }
                let mut fds = [
                    PollFd::new(stream.as_fd(), events),
                    PollFd::new(shutdown.as_fd(), PollFlags::POLLIN),
                ];
                // Closing the writer wakes an idle reader. Exclude the hung-up
                // pipe while draining final bytes, even if a descendant holds the slave.
                let (count, timeout) = if let Some(end) = deadline {
                    let remaining = end
                        .min(idle + Duration::from_millis(50))
                        .saturating_duration_since(Instant::now());
                    if remaining.is_zero() {
                        break;
                    }
                    (1, PollTimeout::from(remaining.as_millis() as u16 + 1))
                } else {
                    (2, PollTimeout::NONE)
                };
                match poll(&mut fds[..count], timeout) {
                    Ok(0) => break,
                    Err(nix::errno::Errno::EINTR) => continue,
                    Err(e) => return Err(e.into()),
                    Ok(_) => (),
                }
                if fds[1].any() == Some(true) {
                    idle = Instant::now();
                    deadline = Some(idle + Duration::from_millis(500));
                }
                let ready = fds[0].revents().unwrap_or(PollFlags::POLLERR);
                if ready.intersects(
                    PollFlags::POLLIN
                        | PollFlags::POLLHUP
                        | PollFlags::POLLERR
                        | PollFlags::POLLNVAL,
                ) {
                    match stream.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            idle = Instant::now();
                            let mut t = grid.lock().map_err(|_| io::ErrorKind::Other)?;
                            pending.extend(t.feed_host(&buf[..n]));
                            if let Some(log) = &output {
                                log.submit(super::history::Frame::Output(buf[..n].to_vec()))
                            }
                            if pending.len() > 1048576 {
                                return Err(io::ErrorKind::OutOfMemory.into());
                            }
                        }
                        Err(e) if e.raw_os_error() == Some(libc::EIO) => break,
                        Err(e)
                            if matches!(
                                e.kind(),
                                io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                            ) =>
                        {
                            ()
                        }
                        Err(e) => return Err(e),
                    }
                }
                if !pending.is_empty() {
                    match stream.write(&pending) {
                        Ok(n) => {
                            pending.drain(..n);
                        }
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => (),
                        Err(e) => return Err(e),
                    }
                }
            }
            Ok(())
        });
        match reader {
            Ok(reader) => Ok(Self {
                master,
                sink,
                last_size: TermSize::cells(cols, rows),
                child: ChildHandle::Direct(child),
                terminal,
                wake: Some(wake),
                reader: Some(reader),
            }),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                Err(e)
            }
        }
    }
    pub fn pid(&self) -> u32 {
        match &self.child {
            ChildHandle::Direct(c) => c.id(),
            ChildHandle::Adopted { pid, .. } => *pid,
        }
    }
    pub(crate) fn exit_code(&mut self) -> io::Result<Option<i32>> {
        use std::os::unix::process::ExitStatusExt;
        Ok(self.child.direct()?.try_wait()?.map(|s| {
            s.code()
                .unwrap_or_else(|| 128 + s.signal().unwrap_or_default())
        }))
    }
    pub fn wait(&mut self) -> io::Result<ExitStatus> {
        let status = self.child.direct()?.wait()?;
        drop(self.wake.take());
        if let Some(reader) = self.reader.take() {
            reader.join().map_err(|_| io::ErrorKind::Other)??
        }
        Ok(status)
    }
    pub fn foreground(&self) -> io::Result<Option<String>> {
        let group = tcgetpgrp(&self.master)?.as_raw();
        if group < 1 {
            return Err(io::ErrorKind::NotFound.into());
        }
        #[cfg(target_os = "linux")]
        {
            if group as u32 == self.pid()
                && let Some(name) = super::observe::Table::capture()?.work(self.pid())?
            {
                return Ok(Some(name));
            }
            super::observe::process_name(group).map(Some)
        }
        #[cfg(target_os = "macos")]
        {
            super::observe::process_name(group).map(Some)
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            Ok((group as u32 != self.pid()).then(|| format!("PID {group}")))
        }
    }
    pub fn stop(&mut self) -> io::Result<ExitStatus> {
        if self.child.direct()?.try_wait()?.is_none() {
            let group = Pid::from_raw(self.pid() as i32);
            let _ = killpg(group, Signal::SIGHUP);
            let start = Instant::now();
            while self.child.direct()?.try_wait()?.is_none() {
                if start.elapsed() >= Duration::from_millis(300) {
                    killpg(group, Signal::SIGKILL)?;
                    break;
                }
                thread::sleep(Duration::from_millis(5))
            }
        }
        self.wait()
    }
}
impl Session for Pty {
    fn echo_enabled(&self) -> io::Result<Option<bool>> {
        use nix::sys::termios::{LocalFlags, tcgetattr};
        Ok(Some(
            tcgetattr(&self.master)?
                .local_flags
                .contains(LocalFlags::ECHO),
        ))
    }
    fn foreground(&self) -> io::Result<Option<String>> {
        Pty::foreground(self)
    }
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.master.write(data)
    }
    fn resize(&mut self, cols: u16, rows: u16) -> io::Result<()> {
        self.resize_size(TermSize::cells(cols, rows))
    }
    fn resize_size(&mut self, size: TermSize) -> io::Result<()> {
        if self.last_size == size {
            return Ok(());
        }
        let mut grid = self.terminal.lock().map_err(|_| io::ErrorKind::Other)?;
        resize(&self.master, winsize(size)?)?;
        let previous = std::mem::replace(&mut self.last_size, size);
        grid.resize_size(size, false);
        let (cols, rows) = (size.cols, size.rows);
        if (cols, rows) != (previous.cols, previous.rows)
            && let Some(log) = &self.sink
        {
            log.submit(super::history::Frame::Resize(cols, rows))
        }
        Ok(())
    }
    fn exited(&mut self) -> io::Result<bool> {
        Ok(self.child.direct()?.try_wait()?.is_some())
    }
    fn screen(&self) -> Arc<Mutex<Terminal>> {
        self.terminal.clone()
    }
}
impl Drop for Pty {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}
#[test]
fn live_pty() {
    let mut cmd = Command::new("/bin/sh");
    cmd.env_clear().env("PATH","/bin:/usr/bin").args(["-c",r#"stty raw -echo min 0 time 15; printf '\033[6n'; got=$(dd bs=6 count=1 2>/dev/null); test "$got" = "$(printf '\033[1;1R')" || exit 1; stty size; exit 17"#]);
    let mut p = Pty::spawn(cmd, 80, 24, 100).unwrap();
    p.resize(99, 31).unwrap();
    assert_eq!(p.wait().unwrap().code(), Some(17));
    assert!(
        p.terminal
            .lock()
            .unwrap()
            .grid()
            .clean_copy()
            .contains("31 99")
    )
}

#[test]
fn echo_and_duplicate_resize() {
    let mut p = Pty::spawn(Command::new("/bin/cat"), 80, 24, 100).unwrap();
    use nix::sys::termios::*;
    let mut attr = tcgetattr(&p.master).unwrap();
    for value in [true, false] {
        attr.local_flags.set(LocalFlags::ECHO, value);
        tcsetattr(&p.master, SetArg::TCSANOW, &attr).unwrap();
        assert_eq!(p.echo_enabled().unwrap(), Some(value));
    }
    // A duplicate must not even reacquire the grid lock or reflow the grid.
    let screen = p.screen();
    screen.lock().unwrap().resize(90, 25, false);
    p.resize(80, 24).unwrap();
    assert_eq!(screen.lock().unwrap().grid().rows.len(), 25);
    p.resize(81, 24).unwrap();
    assert_eq!(screen.lock().unwrap().grid().rows.len(), 24);
}
