//! Exercise the resident process with an isolated settings root and synthetic Telegram service.
#![cfg(target_os = "linux")]
use serde_json::Value;
use std::{
    fs,
    io::Write,
    process::{Command, Output, Stdio},
};
use tempfile::TempDir;
use vibe_registry::spot::transport::FileMockTelegramTransport;
struct Fixture {
    root: TempDir,
}
impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let f = Self { root };
        FileMockTelegramTransport::new(f.root.path().join("mock"))
            .with_state(|s| s.add_user("fixture", "+501", "Fixture", "111", None))
            .unwrap();
        f
    }
    fn configure(&self, cmd: &mut Command) {
        let r = self.root.path();
        cmd.current_dir(r)
            .env("VIBE_SETTINGS", r.join("settings"))
            .env("HOME", r)
            .env("VIBE_SPOT_MOCK_STATE", r.join("mock"))
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY");
    }
    fn run(&self, args: &[&str], input: &str) -> Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_vibe"));
        self.configure(&mut c);
        let mut p = c
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let _ = p.stdin.take().unwrap().write_all(input.as_bytes());
        p.wait_with_output().unwrap()
    }
    fn ok(&self, args: &[&str], input: &str) -> Output {
        let o = self.run(args, input);
        assert!(
            o.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        o
    }
    fn status(&self) -> Value {
        serde_json::from_slice(&self.ok(&["tg", "daemon", "status", "--json"], "").stdout).unwrap()
    }
    fn pty(&self, alias: &str, answer: &str) {
        let script = r#"import os,sys,pty,time,select,signal
pid,fd=pty.fork()
if not pid: os.execv(sys.argv[1],[sys.argv[1],'tg','spot','create',sys.argv[2],'--plain','--title','Fixture'])
buf=b''; count=0; reaped=False; deadline=time.monotonic()+20
try:
 while time.monotonic()<deadline:
  if select.select([fd],[],[],0.1)[0]:
   try: buf+=os.read(fd,4096)
   except OSError: pass
   if b'[y/N]: ' in buf: os.write(fd,sys.argv[3].encode()+b'\n'); count+=1; buf=b''
  done,rc=os.waitpid(pid,os.WNOHANG)
  if done:
   reaped=True; assert count and ((rc==0)==(sys.argv[3]=='y')), (count,rc);break
 else: raise RuntimeError('terminal confirmation timed out')
finally:
 if not reaped: os.kill(pid,signal.SIGKILL); os.waitpid(pid,0)
 os.close(fd)
"#;
        let mut cmd = Command::new("python3");
        self.configure(&mut cmd);
        assert!(
            cmd.args([
                "-I",
                "-c",
                script,
                env!("CARGO_BIN_EXE_vibe"),
                alias,
                answer
            ])
            .status()
            .unwrap()
            .success()
        );
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_vibe"));
        self.configure(&mut cmd);
        let _ = cmd
            .args(["tg", "daemon", "kill"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}
#[test]
fn lifecycle_and_controlling_terminal() {
    let f = Fixture::new();
    f.ok(&["tg", "login"], "+501\n111\n");
    let start = ["tg", "daemon", "start", "--confirm-mode", "tty"];
    f.ok(&start, "");
    let status = f.status();
    assert_eq!(status["running"], true);
    assert_eq!(status["confirm_mode"], "tty");
    assert!(status["port"].as_u64().unwrap() > 0);
    f.ok(&start, "");
    assert_eq!(f.status()["pid"], status["pid"]);
    f.ok(&["tg", "status", "--check"], "");
    assert!(f.status()["reads_served"].as_u64().unwrap() > 0);
    assert!(
        !f.run(
            &[
                "tg", "spot", "create", "piped", "--plain", "--title", "Fixture"
            ],
            "y\n"
        )
        .status
        .success()
    );
    f.pty("declined", "n");
    f.pty("approved", "y");
    let before = f.status();
    f.ok(&["tg", "spot", "pkg", "list", "approved"], "");
    assert!(f.status()["reads_served"].as_u64() > before["reads_served"].as_u64());
    for action in [&["stop"][..], &["kill"][..], &["stop-all", "--force"][..]] {
        f.ok(&start, "");
        let args = [&["tg", "daemon"][..], action].concat();
        f.ok(&args, "");
        assert_eq!(f.status()["running"], false);
        assert!(
            !f.root
                .path()
                .join("settings/tg/private/daemon.json")
                .exists()
        );
    }
    assert!(
        !f.root
            .path()
            .join(".vibe/tg/private/daemon-registry.json")
            .exists()
    );
}
#[test]
fn stale_state_never_signals_an_unrelated_process() {
    let f = Fixture::new();
    let root = f.root.path().join("settings");
    let dir = root.join("tg/private");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("daemon.json"),serde_json::to_vec(&serde_json::json!({"schema":1,"pid":std::process::id(),"port":1234,"token":"a".repeat(64),"settings_dir":root,"started_unix":1,"version":"test","confirm_mode":"tty"})).unwrap()).unwrap();
    f.ok(&["tg", "daemon", "kill"], "");
    assert_eq!(f.status()["running"], false);
}
