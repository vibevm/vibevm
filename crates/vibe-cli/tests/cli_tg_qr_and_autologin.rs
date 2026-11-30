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
fn qr_stays_on_stderr_and_converter_works_offline() {
    let home = tempdir().unwrap();
    let scratch = tempdir().unwrap();
    let state = scratch.path().join("mock");
    FileMockTelegramTransport::new(&state)
        .with_state(|s| {
            s.add_user("u", "+501", "Demo", "111", Some("test-password".into()));
            s.configure_qr_login_script("u", 1, true);
        })
        .unwrap();
    let out = run(
        home.path(),
        &state,
        scratch.path(),
        &["tg", "login", "--qr", "--json"],
        "test-password\n",
    );
    assert!(out.status.success(), "{}", text(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(['█', '▀', '▄'].iter().all(|c| stderr.contains(*c)));
    assert!(stderr.contains("Updated code"));
    assert!(
        !text(&out).contains("test-password")
            && !text(&out).contains("tg://login?")
            && !text(&out).contains("mock_qr_")
    );
    let body: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(body["alias"], "default");
    let listed = run(home.path(), &state, scratch.path(), &["tg", "list"], "");
    assert!(listed.status.success() && text(&listed).contains("Demo"));
    let before = fs::read(&state).unwrap();
    for (cmd, url, want) in [
        ("link", "@Foo", "spot-telegram-foo"),
        (
            "social-link",
            "https://t.me/c/27/11/42?single",
            "spot-telegram-c-27-11-42",
        ),
        ("link", "t.me/team/7", "spot-telegram-team-7"),
        ("link", "spot-telegram-team", "spot-telegram-team"),
        (
            "link",
            "tg://join?invite=abc-def",
            "spot-telegram-i-abc-def",
        ),
    ] {
        let out = run(
            home.path(),
            &state,
            scratch.path(),
            &["--offline", "tg", cmd, url],
            "",
        );
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout), format!("{want}\n"));
        if want.starts_with("spot-telegram-i-") {
            assert!(!String::from_utf8_lossy(&out.stderr).contains("abc-def"));
        }
    }
    let out = run(
        home.path(),
        &state,
        scratch.path(),
        &[
            "--offline",
            "tg",
            "link",
            "https://example.org/bad",
            "--json",
        ],
        "",
    );
    assert!(!out.status.success());
    let out = run(
        home.path(),
        &state,
        scratch.path(),
        &["--offline", "tg", "link", "t.me/Team/10", "--json"],
        "",
    );
    let val: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(val["kind"], "message");
    assert_eq!(before, fs::read(&state).unwrap());
}

#[cfg(target_os = "linux")]
fn pty(settings: &Path, state: &Path, cwd: &Path, args: &[&str]) -> String {
    let driver = r#"import errno,os,pty,select,subprocess,sys,time
pid,m=pty.fork()
if pid==0:os.execv(sys.argv[1],sys.argv[1:])
out=bytearray();stored=False;sent=False;end=time.monotonic()+35;reaped=False
try:
 while time.monotonic()<end:
  if select.select([m],[],[],0.1)[0]:
   try:b=os.read(m,8192)
   except OSError as e:
    if e.errno==errno.EIO:break
    raise
   if not b:break
   out.extend(b)
   if not stored and b'Plain file (unencrypted, lower security)' in out:time.sleep(.08);os.write(m,b'\r');stored=True
   if not sent and b'Phone number' in out:time.sleep(.08);os.write(m,b'\r');sent=True
 else:
  markers=[b'Open Telegram',b'Set a write-protection PIN',b'Join Telegram',b'Password',b'confirm',b'Installing',b'Press',b'passphrase',b'Choose',b'Unlock',b'Link Desktop Device',b'2FA']
  raise RuntimeError(f'CLI timeout: {sys.argv[2:4]}, stages={[x for x in markers if x in out]}, answered={(stored,sent)}' if not b'tg://login' in out[-240:] else 'QR not completed')
 _,status=os.waitpid(pid,0);reaped=True;rc=os.waitstatus_to_exitcode(status)
finally:
 if not reaped:os.kill(pid,9);os.waitpid(pid,0)
 os.close(m)
sys.stdout.buffer.write(out);sys.exit(rc)
"#;
    let out = Command::new("python3")
        .args(["-I", "-c", driver, env!("CARGO_BIN_EXE_vibe")])
        .args(args)
        .env("VIBE_SETTINGS", settings)
        .env("VIBE_SPOT_MOCK_STATE", state)
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .current_dir(cwd)
        .output()
        .unwrap();
    let t = text(&out);
    assert!(out.status.success(), "{t}");
    assert!(
        t.contains("QR code (recommended)") && t.contains('▀'),
        "{t}"
    );
    t
}
#[test]
#[cfg(target_os = "linux")]
fn auto_login_under_pty_continues_original_operations() {
    use vibe_registry::spot::{
        accounts::AccountManager,
        transport::{PeerId, TelegramTransport},
        wire::pack_package_dir,
    };
    let author = tempdir().unwrap();
    let scratch = tempdir().unwrap();
    let project = tempdir().unwrap();
    let state = scratch.path().join("mock");
    let mock = FileMockTelegramTransport::new(&state);
    mock.with_state(|s| {
        s.add_user("author", "+501", "Author", "111", None);
        s.add_user("reader", "+502", "Reader", "222", None);
        s.configure_qr_login_script("reader", 0, false);
    })
    .unwrap();
    let ok = |home: &Path, args: &[&str], input: &str| {
        let out = run(home, &state, project.path(), args, input);
        assert!(out.status.success(), "{}", text(&out));
        text(&out)
    };
    ok(author.path(), &["tg", "login", "--phone"], "+501\n111\n");
    let result = ok(
        author.path(),
        &[
            "tg",
            "spot",
            "create",
            "team",
            "--kind",
            "public-channel",
            "--title",
            "Demo",
            "--plain",
            "--json",
        ],
        "",
    );
    let value: serde_json::Value = serde_json::from_str(&result).unwrap();
    let id = value["peer_id"].as_str().unwrap();
    let username = format!("spot_pub_{}", id.strip_prefix("peer_").unwrap());
    let pkg = scratch.path().join("pkg");
    fs::create_dir_all(pkg.join("vibevm/vibespecs")).unwrap();
    fs::write(pkg.join("vibe.toml"),"[package]\ngroup='org.demo'\nname='fixture'\nversion='1.0.0'\nkind='flow'\nlicense='UPL-1.0'\ndescription='fixture'\n").unwrap();
    fs::write(pkg.join("vibevm/vibespecs/README.md"), "fixture").unwrap();
    ok(
        author.path(),
        &[
            "tg",
            "spot",
            "pkg",
            "publish",
            "team",
            pkg.to_str().unwrap(),
        ],
        "",
    );
    let home1 = tempdir().unwrap();
    pty(
        home1.path(),
        &state,
        project.path(),
        &[
            "tg",
            "spot",
            "add",
            "team",
            &format!("https://t.me/{username}"),
        ],
    );
    assert!(
        AccountManager::from_settings_dir(home1.path())
            .with_keyring(std::sync::Arc::new(
                vibe_registry::spot::accounts::FileMockOsKeyring::beside_mock_state(&state)
            ))
            .resolve_account_for_op(None)
            .is_ok()
    );
    let account = AccountManager::from_settings_dir(author.path())
        .with_keyring(std::sync::Arc::new(
            vibe_registry::spot::accounts::FileMockOsKeyring::beside_mock_state(&state),
        ))
        .resolve_account_for_op(None)
        .unwrap();
    let msg = mock
        .send_document(
            &account.session,
            &PeerId(id.into()),
            "pkg",
            "application/octet-stream",
            &pack_package_dir(&pkg).unwrap().0,
            "",
        )
        .unwrap();
    let link = format!("spot-telegram-{username}-{}", msg.local_msg_id);
    let home2 = tempdir().unwrap();
    fs::write(
        project.path().join("vibe.toml"),
        "[project]\nname='demo'\nversion='1.0.0'\n",
    )
    .unwrap();
    for flags in [
        vec!["install", &link, "--assume-yes"],
        vec!["--unattended", "install", &link],
        vec!["--json", "install", &link],
        vec!["--offline", "install", &link],
    ] {
        let out = run(home2.path(), &state, project.path(), &flags, "");
        assert!(!out.status.success());
        assert!(!text(&out).contains("QR code (recommended)"));
    }
    assert!(
        AccountManager::from_settings_dir(home2.path())
            .with_keyring(std::sync::Arc::new(
                vibe_registry::spot::accounts::FileMockOsKeyring::beside_mock_state(&state)
            ))
            .list_accounts()
            .unwrap()
            .is_empty()
    );
    pty(
        home2.path(),
        &state,
        project.path(),
        &["install", &link, "--assume-yes"],
    );
    assert!(project.path().join("vibe.lock").exists());
    let home3 = tempdir().unwrap();
    let project3 = tempdir().unwrap();
    fs::copy(
        home1.path().join("registry.toml"),
        home3.path().join("registry.toml"),
    )
    .unwrap();
    fs::write(project3.path().join("vibe.toml"),"[project]\nname='demo'\nversion='1.0.0'\n[requires.packages]\n'org.demo/fixture'='=1.0.0'\n").unwrap();
    pty(
        home3.path(),
        &state,
        project3.path(),
        &["install", "--assume-yes"],
    );
    assert!(project3.path().join("vibe.lock").exists());
}
