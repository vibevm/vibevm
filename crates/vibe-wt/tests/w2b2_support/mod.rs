use std::{
    ffi::OsStr,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};

pub fn clean_cmd(program: impl AsRef<OsStr>, home: &Path, cwd: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("XDG_CONFIG_HOME", home.join("xdg"))
        .env("VIBE_SETTINGS", home.join("vibe_settings"))
        .env("PWD", cwd)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", home.join("gitconfig"))
        .env("TERM", "xterm-256color")
        .current_dir(cwd)
        .stdin(Stdio::null());
    for role in ["AUTHOR", "COMMITTER"] {
        cmd.env(format!("GIT_{role}_NAME"), "Test")
            .env(format!("GIT_{role}_EMAIL"), "test@example.invalid");
    }
    cmd
}
pub struct Guard(pub Child);
impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn drain(mut pipe: impl Read + Send + 'static) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut b = vec![];
        pipe.read_to_end(&mut b).unwrap();
        b
    })
}
pub fn wait_bounded_piped(child: Child, timeout: Duration) -> Output {
    collect(Guard(child), timeout)
}
pub fn collect(mut child: Guard, timeout: Duration) -> Output {
    let stdout = drain(child.0.stdout.take().unwrap());
    let stderr = drain(child.0.stderr.take().unwrap());
    let start = Instant::now();
    loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            return Output {
                status,
                stdout: stdout.join().unwrap(),
                stderr: stderr.join().unwrap(),
            };
        }
        assert!(start.elapsed() < timeout, "child timed out");
        thread::sleep(Duration::from_millis(10));
    }
}
pub fn run_bounded(cmd: &mut Command, timeout: Duration) -> Output {
    wait_bounded_piped(
        cmd.stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
        timeout,
    )
}
pub fn vwt_cmd(home: &Path, cwd: &Path) -> Command {
    clean_cmd(env!("CARGO_BIN_EXE_vwt"), home, cwd)
}
pub fn ok(o: Output) -> String {
    assert!(o.status.success(), "{o:?}");
    String::from_utf8(o.stdout).unwrap()
}
pub struct Repo(pub tempfile::TempDir, pub PathBuf);
impl Repo {
    pub fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("project");
        fs::create_dir(&root).unwrap();
        let r = Self(temp, root);
        r.git(&r.1, &["init", "-b", "main"]);
        fs::write(r.1.join(".gitignore"), ".env.vwt\n.env.local\n").unwrap();
        r.commit(&r.1, "base.txt", "base\n");
        r
    }
    pub fn git(&self, p: &Path, args: &[&str]) -> String {
        ok(run_bounded(
            clean_cmd("git", self.0.path(), p).args(args),
            Duration::from_secs(10),
        ))
        .trim()
        .into()
    }
    pub fn commit(&self, p: &Path, file: &str, data: &str) {
        fs::write(p.join(file), data).unwrap();
        self.git(p, &["add", "."]);
        self.git(p, &["commit", "-m", file]);
    }
    pub fn run(&self, p: &Path, args: &[&str]) -> Output {
        run_bounded(
            vwt_cmd(self.0.path(), p).args(args),
            Duration::from_secs(10),
        )
    }
    pub fn wt(&self, p: &Path, args: &[&str]) -> String {
        ok(self.run(p, args))
    }
    pub fn linked(&self, name: &str) -> PathBuf {
        self.wt(&self.1, &["switch", "-c", name, "--no-cd"]);
        self.path(name)
    }
    pub fn path(&self, name: &str) -> PathBuf {
        let list = self.git(&self.1, &["worktree", "list", "--porcelain"]);
        list.lines()
            .filter_map(|l| l.strip_prefix("worktree "))
            .map(PathBuf::from)
            .find(|p| self.git(p, &["branch", "--show-current"]) == name)
            .unwrap()
    }
}

pub fn files(dir: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut all = std::collections::BTreeMap::new();
    if dir.exists() {
        for e in fs::read_dir(dir).unwrap() {
            let path = e.unwrap().path();
            if path.is_dir() {
                all.extend(files(&path))
            } else {
                all.insert(path.clone(), fs::read(path).unwrap());
            }
        }
    }
    all
}
#[cfg(feature = "forge-http")]
pub fn proxy(r: &Repo) {
    use std::{
        io::{ErrorKind, Write},
        net::TcpListener,
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering::SeqCst},
            mpsc,
        },
    };
    let home = r.0.path();
    let m = &r.1;
    let bin = home.join("git_only_bin");
    fs::create_dir(&bin).unwrap();
    std::os::unix::fs::symlink("/usr/bin/git", bin.join("git")).unwrap();
    let listen = || {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.set_nonblocking(true).unwrap();
        l
    };
    let reject = listen();
    let route = listen();
    let config = home.join("xdg/vwt");
    fs::create_dir_all(&config).unwrap();
    fs::write(
        config.join("config.toml"),
        format!(
            "[net]\nhttps_proxy = \"http://{}\"\n",
            route.local_addr().unwrap()
        ),
    )
    .unwrap();
    r.git(
        m,
        &["remote", "add", "origin", "https://github.com/example/demo"],
    );
    r.git(m, &["config", "vwt.default-branch", "main"]);
    let url = format!("http://{}", reject.local_addr().unwrap());
    let cmd = || {
        let mut cmd = vwt_cmd(home, m);
        cmd.env("PATH", &bin)
            .env("NO_PROXY", "")
            .env("no_proxy", "");
        for k in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"] {
            cmd.env(k, &url).env(k.to_lowercase(), &url);
        }
        cmd
    };
    let limit = Duration::from_secs(5);
    let offline = run_bounded(cmd().args(["--offline", "switch", "pr:42"]), limit);
    assert!(!offline.status.success());
    for l in [&reject, &route] {
        assert_eq!(l.accept().unwrap_err().kind(), ErrorKind::WouldBlock)
    }
    struct Done(Arc<AtomicBool>);
    impl Drop for Done {
        fn drop(&mut self) {
            self.0.store(true, SeqCst)
        }
    }
    let done = Done(Arc::new(AtomicBool::new(false)));
    let deadline = Instant::now() + Duration::from_secs(6);
    let start = |l: TcpListener, proxy: bool| {
        let (tx, rx) = mpsc::channel();
        let flag = done.0.clone();
        let join = thread::spawn(move || {
            let mut count = 0;
            let mut line = vec![];
            while Instant::now() < deadline && !flag.load(SeqCst) {
                match l.accept() {
                    Ok((mut s, _)) => {
                        count += 1;
                        if proxy {
                            let timeout = Some(Duration::from_millis(500));
                            s.set_read_timeout(timeout).unwrap();
                            s.set_write_timeout(timeout).unwrap();
                            for byte in (&mut s).take(4096).bytes() {
                                let Ok(b) = byte else { break };
                                if b == 10 || Instant::now() >= deadline {
                                    break;
                                }
                                line.push(b)
                            }
                            let _=s.write_all(b"HTTP/1.1 407 Proxy Authentication Required\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                        }
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(15))
                    }
                    Err(e) => panic!("{e}"),
                }
            }
            let _ = tx.send((count, line));
        });
        (rx, join)
    };
    let (a, t) = start(reject, false);
    let (b, u) = start(route, true);
    let routed = run_bounded(cmd().args(["switch", "pr:42"]), limit);
    done.0.store(true, SeqCst);
    let ar = a.recv_timeout(limit);
    let br = b.recv_timeout(limit);
    let joins = (t.join(), u.join());
    joins.0.unwrap();
    joins.1.unwrap();
    assert!(!routed.status.success());
    assert_eq!(ar.unwrap().0, 0);
    assert!(
        br.unwrap().1.starts_with(b"CONNECT api.github.com:443 "),
        "{routed:?}"
    );
}
