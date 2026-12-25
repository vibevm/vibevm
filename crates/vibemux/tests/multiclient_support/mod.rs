#![deny(unsafe_code)]
use std::{
    env, fs,
    process::Command,
    thread,
    time::{Duration, Instant},
};
use vibe_mux::{
    daemon::{Session, unix::Pty},
    term::{Color, Grid},
};

// Bound the number of shell and server processes even on high-core builders.
static SESSION: std::sync::Mutex<()> = std::sync::Mutex::new(());
pub struct Mux {
    root: tempfile::TempDir,
    server: std::process::Child,
    _guard: std::sync::MutexGuard<'static, ()>,
}
pub struct Client(Pty);
const TIMEOUT: Duration = Duration::from_secs(8);
impl Mux {
    fn binary(root: &std::path::Path) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_vibemux"));
        c.env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", root)
            .env("XDG_RUNTIME_DIR", root)
            .env("LC_ALL", "C")
            .env("TERM", "xterm-256color")
            .env("COLORTERM", "truecolor")
            .env("SHELL", "/bin/sh")
            .current_dir(root);
        c
    }
    fn cmd(&self) -> Command {
        let mut c = Self::binary(self.root.path());
        c.args(["-L", "mc"]);
        c
    }
    pub fn run(&self, args: &[&str]) -> String {
        let mut c = assert_cmd::Command::from_std(self.cmd());
        let out = c.timeout(TIMEOUT).args(args).assert().success();
        String::from_utf8(out.get_output().stdout.clone()).unwrap()
    }
    fn start(&self, args: &[&str], cols: u16, rows: u16) -> Client {
        let mut cmd = self.cmd();
        cmd.args(args);
        let c = Client(Pty::spawn(cmd, cols, rows, 100).unwrap());
        c.see("Ctrl+B");
        c
    }
    pub fn pair() -> (Self, Client, Client) {
        let guard = SESSION.lock().unwrap_or_else(|e| e.into_inner());
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("vibemux/mc.sock");
        let server = Self::binary(root.path())
            .arg("--serve")
            .arg(&path)
            .spawn()
            .unwrap();
        let mut m = Self {
            root,
            server,
            _guard: guard,
        };
        let start = Instant::now();
        while !path.exists() {
            assert!(
                m.server.try_wait().unwrap().is_none() && start.elapsed() < TIMEOUT,
                "server did not publish socket"
            );
            thread::sleep(Duration::from_millis(10));
        }
        let a = m.start(&["new-session", "-s", "demo"], 120, 36);
        let solo = a.see("demo");
        assert!(!solo[0].contains("client"));
        let b = m.start(&["attach", "-t", "demo"], 100, 30);
        for c in [&a, &b] {
            c.see("demo · 2 clients");
        }
        (m, a, b)
    }
    pub fn settings_path(&self) -> std::path::PathBuf {
        self.root.path().join(".vibe/settings.toml")
    }
    pub fn viewer(&self) -> Client {
        self.start(&["attach", "-r", "-t", "demo"], 90, 27)
    }
    pub fn rejoin(&self) -> Client {
        self.start(&["attach", "-t", "demo"], 120, 36)
    }
}
impl Drop for Mux {
    fn drop(&mut self) {
        let _ = assert_cmd::Command::from_std(self.cmd())
            .timeout(TIMEOUT)
            .arg("kill-server")
            .output();
        let start = Instant::now();
        while matches!(self.server.try_wait(), Ok(None)) && start.elapsed() < TIMEOUT {
            thread::sleep(Duration::from_millis(10));
        }
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}
impl Client {
    pub fn send(&mut self, s: &str) {
        assert_eq!(self.0.write(s.as_bytes()).unwrap(), s.len());
    }
    pub fn prefix(&mut self, s: &str) {
        self.send(&format!("\x02{s}"));
    }
    fn grid(&self) -> Grid {
        let start = Instant::now();
        loop {
            let t = self.0.terminal.lock().unwrap();
            if !t.synchronized(Instant::now()) {
                return t.grid().clone();
            }
            drop(t);
            assert!(start.elapsed() < TIMEOUT);
            thread::sleep(Duration::from_millis(5));
        }
    }
    #[track_caller]
    pub fn until(&self, why: &str, p: impl Fn(&[String]) -> bool) -> Vec<String> {
        let start = Instant::now();
        loop {
            let text = self.grid().screen_copy(false);
            let lines = text.split('\n').map(str::to_owned).collect::<Vec<_>>();
            if p(&lines) {
                return lines;
            }
            assert!(start.elapsed() < TIMEOUT, "waiting for {why}:\n{text}");
            thread::sleep(Duration::from_millis(15));
        }
    }
    #[track_caller]
    pub fn see(&self, s: &str) -> Vec<String> {
        self.until(s, |l| l.iter().any(|r| r.contains(s)))
    }
    #[track_caller]
    pub fn gone(&self, s: &str) {
        self.until(&format!("absence of {s}"), |l| {
            l.iter().all(|r| !r.contains(s))
        });
    }
    pub fn exit(mut self, message: &str) {
        let start = Instant::now();
        while !self.0.exited().unwrap() {
            assert!(start.elapsed() < TIMEOUT, "waiting for {message}");
            thread::sleep(Duration::from_millis(10));
        }
        let status = self.0.wait().unwrap();
        let text = self.grid().screen_copy(false);
        assert_eq!(status.code(), Some(0), "{text}");
        assert!(
            text.contains(message) && !text.contains("not attached"),
            "{text}"
        );
    }
    pub fn amber(&self) {
        let g = self.grid();
        let row = &g.rows[0];
        let cell = row.cells.iter().find(|c| c.text == "S").unwrap();
        assert!(
            matches!(cell.style.fg,Color::Rgb(r,g,b) if r>g && g>b),
            "{:?}",
            cell.style
        );
    }
    // The client sends incremental updates. Export the resulting terminal cells, not just the last delta.
    pub fn capture(&self, name: &str) {
        use std::fmt::Write;
        let Some(dir) = env::var_os("VIBEMUX_MC_CAPTURE_DIR") else {
            return;
        };
        fs::create_dir_all(&dir).unwrap();
        let grid = self.grid();
        let mut ansi = String::new();
        for (i, row) in grid.rows.iter().enumerate() {
            if i > 0 {
                ansi.push('\n');
            }
            let mut last = None;
            for cell in &row.cells {
                if cell.continuation {
                    continue;
                }
                let s = cell.style;
                if last != Some(s) {
                    ansi.push_str("\x1b[0");
                    for (on, code) in [
                        (s.bold, 1),
                        (s.dim, 2),
                        (s.italic, 3),
                        (s.underline, 4),
                        (s.reverse, 7),
                        (s.strike, 9),
                    ] {
                        if on {
                            write!(ansi, ";{code}").unwrap();
                        }
                    }
                    for (ch, c) in [(38, s.fg), (48, s.bg)] {
                        match c {
                            Color::Rgb(r, g, b) => write!(ansi, ";{ch};2;{r};{g};{b}").unwrap(),
                            Color::Indexed(n) => write!(ansi, ";{ch};5;{n}").unwrap(),
                            Color::Default => (),
                        }
                    }
                    ansi.push('m');
                    last = Some(s);
                }
                ansi.push_str(if cell.text.is_empty() {
                    " "
                } else {
                    &cell.text
                });
            }
            ansi.push_str("\x1b[0m");
        }
        fs::write(
            std::path::Path::new(&dir).join(format!("{name}.ansi")),
            ansi,
        )
        .unwrap();
    }
}
