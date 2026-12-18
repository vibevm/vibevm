//! Isolated CLI regressions from phone enrollment and registry publishing.
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};
use tempfile::TempDir;
use vibe_registry::spot::transport::{FileMockTelegramTransport, PeerId, PeerKind};
struct Fixture {
    root: TempDir,
    mock: FileMockTelegramTransport,
}
impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("cwd")).unwrap();
        let mock = FileMockTelegramTransport::new(root.path().join("mock"));
        mock.with_state(|s| {
            s.add_user("a", "+501", "Example User", "111", None);
            s.set_account_username("a", Some("example".into())).unwrap();
            s.configure_qr_login_script("a", 0, false);
        })
        .unwrap();
        Self { root, mock }
    }
    fn setup(&self, c: &mut Command) {
        let r = self.root.path();
        c.current_dir(r.join("cwd"))
            .env("HOME", r)
            .env("VIBE_SETTINGS", r.join("settings"))
            .env("VIBE_SPOT_MOCK_STATE", r.join("mock"))
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY");
    }
    fn run(&self, args: &[&str], input: &str) -> Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_vibe"));
        self.setup(&mut c);
        let mut child = c
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
        child.wait_with_output().unwrap()
    }
    fn ok(&self, args: &[&str], input: &str) -> Output {
        let out = self.run(args, input);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        out
    }
}
#[test]
fn clap_refusals_keep_schema_not_values() {
    let f = Fixture::new();
    let out = f.run(&["tg", "default"], "");
    let msg = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success()
            && msg.contains("<NAME>")
            && msg.contains("Usage: vibe tg default")
            && msg.contains("missing required"),
        "{msg}"
    );
    for args in [
        &["tg", "login", "--bad-flag", "SECRET_FIXTURE"][..],
        &["secrets", "create", "--SECRET_FIXTURE"][..],
        &["tg", "SECRET_FIXTURE"][..],
    ] {
        let out = f.run(args, "");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success() && !err.contains("SECRET_FIXTURE") && err.contains("[REDACTED]"),
            "protected diagnostic mismatch"
        );
    }
}
fn package(path: &Path) {
    fs::create_dir_all(path.join("vibevm/vibespecs/common")).unwrap();
    fs::write(
        path.join("vibevm/vibespecs/common/TEST.xml"),
        "<spec xmlns=\"https://vibevm.org/spec/1\"><title id=\"root\">Fixture</title></spec>\n",
    )
    .unwrap();
    fs::write(path.join("vibe.toml"),"[package]\ngroup='org.demo'\nname='fixture'\nkind='flow'\nversion='1.0.0'\nlicense='UPL-1.0'\ndescription='demo'\n").unwrap();
}
#[test]
fn publish_without_project_and_post_to_private_destinations() {
    let f = Fixture::new();
    let login = f.ok(&["tg", "login", "--json"], "+501\n111\n");
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&login.stdout).unwrap()["username"],
        "example"
    );
    assert!(String::from_utf8_lossy(&login.stderr).contains("Login code sent via Telegram app"));
    f.ok(&["tg", "spot", "create", "demo", "--title", "Demo"], "");
    let pkg = f.root.path().join("pkg");
    package(&pkg);
    let mut args = vec![
        "registry",
        "publish",
        pkg.to_str().unwrap(),
        "--registry",
        "demo",
        "--description",
        "fixture",
        "--dry-run",
    ];
    f.ok(&args, "");
    args.pop();
    f.ok(&args, "");
    for (kind, id) in [
        (PeerKind::PrivateChannel, "peer_440"),
        (PeerKind::BasicGroup, "peer_441"),
    ] {
        let basic = kind == PeerKind::BasicGroup;
        let invite = f
            .mock
            .with_state(|s| {
                s.seed_peer(PeerId(id.into()), kind, "Destination", "", None, "a", true)
            })
            .unwrap();
        let out = f.ok(
            &[
                "tg",
                "spot",
                "export-access",
                "demo",
                "--zip",
                "--post",
                &format!("https://t.me/+{invite}"),
                "--yes",
                "--json",
            ],
            "",
        );
        let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        if basic {
            assert!(
                json["share_url"].is_null()
                    && String::from_utf8_lossy(&out.stderr).contains("Access file sent")
            );
        } else {
            assert!(
                json["share_url"]
                    .as_str()
                    .unwrap()
                    .starts_with("https://t.me/c/440/")
            );
            assert!(
                json["social_link"]
                    .as_str()
                    .unwrap()
                    .starts_with("spot-telegram-c-440-")
            );
        }
    }
}
#[cfg(target_os = "linux")]
#[test]
fn masked_pin_retry_cancel_and_preflight() {
    let driver = r#"import os,pty,select,sys,time,signal
pid,fd=pty.fork()
if not pid:os.execv(sys.argv[1],[sys.argv[1],'tg','login','--qr'])
mode=sys.argv[2];steps=[(b'Plain file (unencrypted, lower security)',b'\r')]
if mode=='preflight':steps += [(b'Use unencrypted storage instead?',b'\r')]
else:steps += [(b'Set a write-protection PIN?',b'k\r'),(b'Optional: set write-protection PIN',b'12\r'),(b'Optional: set write-protection PIN',b'123x\x7f4\r'),(b'Confirm write-protection PIN',b'4321\r'),(b'Optional: set write-protection PIN',b'\r')]
seen=b'';pending=b'';done=False;end=time.monotonic()+20
try:
 while time.monotonic()<end:
  if select.select([fd],[],[],0.1)[0]:
   try: data=os.read(fd,8192)
   except OSError: data=b''
   seen+=data;pending+=data
   if steps and steps[0][0] in pending:
    token,reply=steps.pop(0);pending=b'';time.sleep(.07)
    for byte in reply:os.write(fd,bytes([byte]));time.sleep(.025)
  finished,rc=os.waitpid(pid,os.WNOHANG)
  if finished:
   done=True
   while True:
    try: data=os.read(fd,8192)
    except OSError: break
    if not data:break
    seen+=data
   break
 assert done and not steps
 if mode=='preflight':assert rc!=0 and b'Secret Service' in seen and b'Telegram login method' not in seen
 else:
  assert rc==0, 'exit status'
  assert b'PINs did not match' in seen, 'mismatch notice'
  assert b'Skipped write-protection PIN' in seen, 'skip notice'
  assert b'\x08 \x08' in seen and b'**' in seen, 'mask editing'
  assert b'123x' not in seen, 'raw PIN was echoed'
  assert seen.index(b'Logged in Telegram account')<seen.index(b'Optional: set'), 'success order'
finally:
 if not done:os.kill(pid,signal.SIGKILL);os.waitpid(pid,0)
 os.close(fd)
"#;
    for mode in ["preflight", "pin"] {
        let f = Fixture::new();
        if mode == "preflight" {
            fs::create_dir(f.root.path().join("mock.keyring.json")).unwrap();
        }
        let mut c = Command::new("python3");
        f.setup(&mut c);
        assert!(
            c.args(["-I", "-c", driver, env!("CARGO_BIN_EXE_vibe"), mode])
                .status()
                .unwrap()
                .success()
        );
        if mode == "pin" {
            let out = f.ok(&["tg", "status", "--json"], "");
            assert_eq!(
                serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()["write_pin_enabled"],
                false
            );
        } else {
            assert!(
                f.mock
                    .with_state(|s| s.recorded_calls().is_empty())
                    .unwrap()
            );
        }
    }
}
