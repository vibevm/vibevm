//! Real process election, ownership failures and ambiguous application replies.
#![cfg(unix)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use jsonslug::{
    JsonslugError as Error,
    daemon::{Mode, Operation as Op, Options, Request, execute},
};
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
struct F {
    tmp: tempfile::TempDir,
    o: Options,
    db: PathBuf,
}
impl F {
    fn new() -> Self {
        let tmp = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let bin = tmp.path().join("jsonslug");
        assert!(
            Command::new("install")
                .args(["-m", "700", env!("CARGO_BIN_EXE_jsonslug")])
                .arg(&bin)
                .status()
                .unwrap()
                .success()
        );
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
        let mut o = Options::new(tmp.path().join("run"), bin);
        o.idle_exit = Some(Duration::from_secs(20));
        let db = tmp.path().join("data/doc.db");
        Self { tmp, o, db }
    }
    fn r(&self, op: Op) -> Request {
        Request::new(self.db.clone(), op)
    }
    fn call(&self, op: Op) -> Value {
        execute(&self.o, &self.r(op)).unwrap()
    }
    fn path(&self) -> PathBuf {
        self.o.runtime_dir.join("daemon.json")
    }
    fn state(&self) -> Value {
        serde_json::from_slice(&fs::read(self.path()).unwrap()).unwrap()
    }
    fn set(&self, v: &Value) {
        jsonslug::replace_private(&self.path(), &serde_json::to_vec(v).unwrap()).unwrap();
    }
}
impl Drop for F {
    fn drop(&mut self) {
        let _ = execute(&self.o, &self.r(Op::Shutdown));
    }
}
fn until(f: impl Fn() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(start.elapsed() < Duration::from_secs(8));
        std::thread::sleep(Duration::from_millis(5))
    }
}
#[test]
#[ignore = "subprocess entry point"]
fn jsl3_child() {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).unwrap();
    let (p, i): (PathBuf, usize) = serde_json::from_str(&input).unwrap();
    fs::write(p.join(format!("ready{i}")), []).unwrap();
    until(|| p.join("go").exists());
    let bin = p.join("jsonslug");
    let run = p.join("run");
    let db = p.join("data/doc.db");
    let mut o = Options::new(run.clone(), bin.clone());
    o.idle_exit = Some(Duration::from_secs(20));
    let key = format!("k{i}");
    if i % 2 == 0 {
        let r = Request::new(
            db.clone(),
            Op::Set {
                path: vec![key],
                value: i.into(),
            },
        );
        execute(&o, &r).unwrap();
    } else {
        assert!(
            Command::new(bin)
                .arg("--runtime-dir")
                .arg(run)
                .arg("--db")
                .arg(&db)
                .args(["--idle-exit-secs", "20", "set", &key, &i.to_string()])
                .status()
                .unwrap()
                .success()
        );
    }
    let status = execute(&o, &Request::new(db, Op::Leader)).unwrap();
    fs::write(p.join(format!("leader{i}")), status["pid"].to_string()).unwrap();
}
#[cfg(target_os = "linux")]
#[test]
fn jsl3_twenty_cold_processes_crash_and_recover() {
    let f = F::new();
    let harness = fs::read_link("/proc/self/exe").unwrap();
    let mut children = vec![];
    for i in 0..20 {
        let mut ch = Command::new(&harness)
            .args(["--ignored", "--exact", "jsl3_child"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        serde_json::to_writer(ch.stdin.take().unwrap(), &(f.tmp.path(), i)).unwrap();
        children.push(ch);
    }
    until(|| (0..20).all(|i| f.tmp.path().join(format!("ready{i}")).exists()));
    fs::write(f.tmp.path().join("go"), []).unwrap();
    for mut ch in children {
        assert!(ch.wait().unwrap().success())
    }
    let leader = f.call(Op::Leader);
    for i in 0..20 {
        assert_eq!(
            fs::read_to_string(f.tmp.path().join(format!("leader{i}"))).unwrap(),
            leader["pid"].to_string()
        );
    }
    let result = f.call(Op::Get { path: vec![] });
    assert_eq!(result["revision"], 20);
    for i in 0..20 {
        assert_eq!(result["values"][0][format!("k{i}")], i);
    }
    let lock = fs::File::open(f.o.runtime_dir.join("spawn.lock")).unwrap();
    lock.try_lock().unwrap();
    drop(lock);
    let old = f.state();
    assert!(
        Command::new(&f.o.current_exe)
            .arg("--runtime-dir")
            .arg(&f.o.runtime_dir)
            .args(["daemon", "serve"])
            .status()
            .unwrap()
            .success()
    );
    assert!(old == f.state());
    assert!(
        Command::new("kill")
            .args(["-KILL", &leader["pid"].to_string()])
            .status()
            .unwrap()
            .success()
    );
    until(|| TcpStream::connect(("127.0.0.1", old["port"].as_u64().unwrap() as u16)).is_err());
    assert_eq!(f.call(Op::Status)["revision"], 20);
    assert_ne!(leader["pid"], f.call(Op::Leader)["pid"]);
    assert!(old["instance_id"] != f.state()["instance_id"]);
}
fn read_frame(s: &mut TcpStream) -> Vec<u8> {
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut h = [0; 4];
    s.read_exact(&mut h).unwrap();
    let n = u32::from_be_bytes(h) as usize;
    assert!(n < 1 << 20);
    let mut b = vec![0; n];
    s.read_exact(&mut b).unwrap();
    b
}
fn send(s: &mut TcpStream, b: &[u8]) {
    s.write_all(&(b.len() as u32).to_be_bytes()).unwrap();
    s.write_all(b).unwrap();
}
fn relay(a: &mut TcpStream, b: &mut TcpStream) {
    send(b, &read_frame(a))
}
#[test]
fn jsl3_lost_reply_and_durable_key() {
    let f = F::new();
    f.call(Op::Start);
    let old = f.state();
    let real = old["port"].as_u64().unwrap() as u16;
    let proxy = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mut redirected = old.clone();
    redirected["port"] = proxy.local_addr().unwrap().port().into();
    f.set(&redirected);
    let t = std::thread::spawn(move || {
        let (mut c, _) = proxy.accept().unwrap();
        let mut s = TcpStream::connect(("127.0.0.1", real)).unwrap();
        for _ in 0..2 {
            relay(&mut c, &mut s);
            relay(&mut s, &mut c)
        }
        relay(&mut c, &mut s);
        let v: Value = serde_json::from_slice(&read_frame(&mut s)).unwrap();
        assert_eq!(v["Ok"]["revision"], 1);
    });
    let mut req = f.r(Op::Eval {
        filter: ".x += 1".into(),
        write: true,
    });
    req.idempotency_key = Some("increment-once".into());
    assert!(matches!(execute(&f.o, &req), Err(Error::OutcomeUnknown)));
    t.join().unwrap();
    f.set(&old);
    f.call(Op::Evict);
    assert_eq!(
        execute(&f.o, &req).unwrap(),
        json!({"revision":1,"changed":true})
    );
    assert_eq!(
        f.call(Op::Get {
            path: vec!["x".into()]
        })["values"],
        json!([1])
    );
}
#[test]
fn jsl3_auth_protocol_and_mode_are_fail_closed() {
    let f = F::new();
    f.call(Op::Start);
    let old = f.state();
    let r = f.r(Op::Set {
        path: vec!["forbidden".into()],
        value: 1.into(),
    });
    assert_eq!(
        fs::metadata(f.path()).unwrap().permissions().mode() & 0o777,
        0o600
    );
    fs::set_permissions(f.path(), fs::Permissions::from_mode(0o644)).unwrap();
    assert!(matches!(execute(&f.o, &r), Err(Error::Io(_))));
    fs::set_permissions(f.path(), fs::Permissions::from_mode(0o600)).unwrap();
    let mut bad = old.clone();
    bad["protocol_version"] = 2.into();
    f.set(&bad);
    assert!(matches!(execute(&f.o, &r), Err(Error::Protocol)));
    assert!(f.state() == bad);
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    bad = old.clone();
    bad["port"] = listener.local_addr().unwrap().port().into();
    f.set(&bad);
    let t = std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let _hello = read_frame(&mut s);
        send(
            &mut s,
            &serde_json::to_vec(&("1".repeat(64), "0".repeat(64))).unwrap(),
        );
        assert_eq!(s.read(&mut [0]).unwrap(), 0);
    });
    assert!(matches!(execute(&f.o, &r), Err(Error::Authentication)));
    t.join().unwrap();
    f.set(&old);
    let mut s = TcpStream::connect(("127.0.0.1", old["port"].as_u64().unwrap() as u16)).unwrap();
    send(
        &mut s,
        &serde_json::to_vec(&(1, 1, "0".repeat(64))).unwrap(),
    );
    let _proof = read_frame(&mut s);
    send(&mut s, &serde_json::to_vec(&"0".repeat(64)).unwrap());
    assert_eq!(s.read(&mut [0]).unwrap(), 0);
    assert!(!f.db.exists());
}
#[test]
fn jsl3_discovery_refuses_unusable_candidates() {
    let f = F::new();
    let mut o = f.o.clone();
    o.mode = Mode::Daemon;
    o.current_exe = f.tmp.path().join("absent/app");
    let script = f.tmp.path().join("shim");
    fs::write(&script, b"#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    let bad = f.tmp.path().join("wrong");
    fs::copy("/bin/true", &bad).unwrap();
    fs::set_permissions(&bad, fs::Permissions::from_mode(0o700)).unwrap();
    for p in [script, bad] {
        o.pinned = Some(p);
        o.search_path = vec![Path::new(".").into()];
        assert!(matches!(
            execute(&o, &f.r(Op::Start)),
            Err(Error::Unavailable)
        ));
        assert!(!f.path().exists());
    }
    o.mode = Mode::Auto;
    assert!(execute(&o, &f.r(Op::Status)).is_ok());
    assert!(!f.path().exists());
}
