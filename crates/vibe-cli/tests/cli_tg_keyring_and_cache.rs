//! Ordinary chat links enroll without a key or access file.
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use tempfile::tempdir;
use vibe_registry::spot::transport::FileMockTelegramTransport;

fn run(settings: &Path, state: &Path, cwd: &Path, args: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .current_dir(cwd)
        .env("VIBE_SETTINGS", settings)
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .env("VIBE_SPOT_MOCK_STATE", state)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn keyring_login_pin_clear_and_account_cleanup() {
    use vibe_registry::spot::{
        accounts::{AccountManager, FileMockOsKeyring},
        transport::{PeerCacheStorage, PersistentPeerCache},
    };
    let home = tempdir().unwrap();
    let scratch = tempdir().unwrap();
    let state = scratch.path().join("mock");
    FileMockTelegramTransport::new(&state)
        .with_state(|s| s.add_user("u", "+501", "User", "111", None))
        .unwrap();
    let ok = |args: &[&str], input: &str| {
        let out = run(home.path(), &state, scratch.path(), args, input);
        assert!(out.status.success(), "{}", text(&out));
        String::from_utf8(out.stdout).unwrap()
    };
    ok(&["tg", "login"], "+501\n111\n");
    let status =
        || serde_json::from_str::<serde_json::Value>(&ok(&["tg", "status", "--json"], "")).unwrap();
    let a = status();
    assert_eq!(a["protection"], "os_keyring");
    let id = a["account_id"].as_str().unwrap();
    let m = AccountManager::from_settings_dir(home.path()).with_keyring(std::sync::Arc::new(
        FileMockOsKeyring::beside_mock_state(&state),
    ));
    let session = m.layout().session_path(id).unwrap();
    assert!(
        fs::read_to_string(&session)
            .unwrap()
            .starts_with("vibe-tg-sealed-v1:")
    );
    ok(&["tg", "protect"], "4526\n4526\n");
    assert_eq!(status()["write_pin_enabled"], true);
    assert!(m.verify_write_pin(id, "4526").unwrap());
    ok(&["tg", "protect", "--clear"], "4526\n");
    assert_eq!(status()["write_pin_enabled"], false);
    ok(&["tg", "protect"], "4526\n4526\n");
    m.save(id, &PersistentPeerCache::default()).unwrap();
    let cache = m.layout().peer_cache_path(id).unwrap();
    ok(&["tg", "cache", "clear"], "");
    assert!(cache.exists());
    ok(&["tg", "remove", "default", "--yes"], "");
    assert!(!cache.exists() && !session.exists());
    let keys = fs::read_to_string(state.with_extension("keyring.json")).unwrap();
    assert!(!keys.contains(id));
}
#[test]
#[cfg(target_os = "linux")]
fn tty_storage_choices_and_unavailable_fallback() {
    let driver = r#"import os,pty,select,sys,time
pid,fd=pty.fork()
if pid==0:os.execv(sys.argv[1],[sys.argv[1],'tg','login','--qr'])
mode=sys.argv[2]; steps=[(b'Plain file (unencrypted, lower security)',b'\x1b[B' if mode=='plain' else b'')]
if mode=='protected':steps.append((b'Set a write-protection PIN?',b''))
if mode in ('accept','cancel'):steps.append((b'Use unencrypted storage instead?',b'\x1b[A' if mode=='accept' else b''))
out=b'';end=time.monotonic()+25
try:
 while time.monotonic()<end:
  if not select.select([fd],[],[],0.2)[0]:continue
  try:v=os.read(fd,8192)
  except OSError:break
  if not v:break
  out+=v
  if steps and steps[0][0] in out:os.write(fd,steps.pop(0)[1]+b'\n')
 else:os.kill(pid,9);raise RuntimeError('terminal timeout')
finally:os.close(fd)
_,code=os.waitpid(pid,0);assert not steps and (code==0)==(mode!='cancel');assert b'unencrypted' in out and b'Malware' in out
"#;
    for mode in ["protected", "plain", "accept", "cancel"] {
        let h = tempdir().unwrap();
        let scratch = tempdir().unwrap();
        let state = scratch.path().join("mock");
        FileMockTelegramTransport::new(&state)
            .with_state(|s| {
                s.add_user("u", "+501", "User", "111", None);
                s.configure_qr_login_script("u", 0, false);
            })
            .unwrap();
        let mock_keys = scratch.path().join("mock.keyring.json");
        if matches!(mode, "accept" | "cancel") {
            fs::create_dir(&mock_keys).unwrap();
        }
        let out = Command::new("python3")
            .args(["-I", "-c", driver, env!("CARGO_BIN_EXE_vibe"), mode])
            .env("VIBE_SETTINGS", h.path())
            .env("VIBE_SPOT_MOCK_STATE", &state)
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .current_dir(scratch.path())
            .output()
            .unwrap();
        assert!(out.status.success(), "{mode}: {}", text(&out));
        let manifest = h.path().join("tg/private/accounts.toml");
        if mode == "cancel" {
            assert!(!manifest.exists());
        } else {
            let s = fs::read_to_string(manifest).unwrap();
            assert!(s.contains(if mode == "protected" {
                "os_keyring"
            } else {
                "file_only"
            }));
            if mode == "plain" {
                assert!(!mock_keys.exists());
            }
        }
    }
}
