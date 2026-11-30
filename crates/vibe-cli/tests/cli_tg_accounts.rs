//! End-to-end CLI test for `vibe tg` against cross-process `FileMockTelegramTransport`.

use std::io::Write;
use std::process::{Command, Stdio};

use tempfile::TempDir;
use vibe_registry::spot::transport::{FileMockTelegramTransport, MockState};

fn vibe_bin() -> &'static str {
    env!("CARGO_BIN_EXE_vibe")
}

fn run_vibe(
    settings: &std::path::Path,
    mock_path: &std::path::Path,
    args: &[&str],
    stdin_data: Option<&str>,
) -> std::process::Output {
    let mut cmd = Command::new(vibe_bin());
    cmd.args(args)
        .env("VIBE_SETTINGS", settings)
        .env("VIBE_SPOT_MOCK_STATE", mock_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if stdin_data.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    let mut child = cmd.spawn().expect("spawn vibe");
    if let Some(input) = stdin_data {
        let mut stdin = child.stdin.take().expect("stdin");
        stdin.write_all(input.as_bytes()).expect("write stdin");
    }
    child.wait_with_output().expect("wait vibe")
}

#[test]
fn cli_tg_account_lifecycle_against_mock() {
    let settings = TempDir::new().unwrap();
    let mock_dir = TempDir::new().unwrap();
    let mock_path = mock_dir.path().join("mock-tg.json");

    let mut state = MockState::new();
    state.add_user(
        "u1",
        "+15550001",
        "Alice",
        "12345",
        Some("2fa-secret-canary".into()),
    );
    state.add_user("u2", "+15550002", "Bob", "67890", None);
    FileMockTelegramTransport::new(&mock_path)
        .init_state(&state)
        .unwrap();

    // 1. Login first account via stdin -> becomes default, zero secret leakage in stdout/stderr.
    let out = run_vibe(
        settings.path(),
        &mock_path,
        &["tg", "login", "--json"],
        Some("+15550001\n12345\n2fa-secret-canary\n"),
    );
    assert!(
        out.status.success(),
        "login failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stdout.contains("\"alias\": \"default\""));
    assert!(!stdout.contains("2fa-secret-canary"));
    assert!(!stderr.contains("2fa-secret-canary"));
    assert!(!stdout.contains("+15550001"));

    // 2. Login second account named `work`.
    let out = run_vibe(
        settings.path(),
        &mock_path,
        &["tg", "login", "--name", "work", "--json"],
        Some("+15550002\n67890\n"),
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    // 3. Switch default atomically to `work` and verify via `vibe tg status --check --json`.
    let out = run_vibe(
        settings.path(),
        &mock_path,
        &["tg", "default", "work", "--json"],
        None,
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = run_vibe(
        settings.path(),
        &mock_path,
        &["tg", "status", "--check", "--json"],
        None,
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("\"alias\": \"work\""));

    // 4. Offline logout refuses cleanly without claiming revocation.
    let out = run_vibe(
        settings.path(),
        &mock_path,
        &["--offline", "tg", "logout", "work", "--yes"],
        None,
    );
    assert!(!out.status.success());

    // 5. Malformed CLI invocation never echoes mistakenly supplied secret token.
    let out = run_vibe(
        settings.path(),
        &mock_path,
        &["tg", "login", "--secret-canary=SHOULD_NOT_ECHO"],
        None,
    );
    assert!(!out.status.success());
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!combined.contains("SHOULD_NOT_ECHO"));

    // 6. Local remove of `work` promotes sole remaining account automatically.
    let out = run_vibe(
        settings.path(),
        &mock_path,
        &["tg", "remove", "work", "--yes", "--json"],
        None,
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let body = String::from_utf8_lossy(&out.stdout);
    assert!(body.contains("\"revoked_on_server\": false"));
    assert!(body.contains("PromotedToSoleRemaining"));
}

#[test]
fn cli_tg_spot_end_to_end_against_mock() {
    let settings_a = TempDir::new().unwrap();
    let settings_b = TempDir::new().unwrap();
    let scratch = TempDir::new().unwrap();
    let mock_path = scratch.path().join("mock_spot.json");
    let mock = FileMockTelegramTransport::new(&mock_path);
    mock.with_state(|s| {
        s.add_user("u_a", "+15551110001", "Author A", "11111", None);
        s.add_user("u_b", "+15551110002", "Reader B", "22222", None);
    })
    .unwrap();

    // Prepare a real valid Vibe package directory.
    let pkg_dir = scratch.path().join("pkg_v1");
    std::fs::create_dir_all(pkg_dir.join("vibevm/vibespecs/common")).unwrap();
    std::fs::write(
        pkg_dir.join("vibe.toml"),
        "[package]\ngroup = \"org.demo\"\nname = \"spot-demo\"\nversion = \"1.0.0\"\nkind = \"flow\"\nlicense = \"UPL-1.0\"\ndescription = \"CLI Spot demo\"\n",
    )
    .unwrap();
    std::fs::write(
        pkg_dir.join("vibevm/vibespecs/common/HELLO.xml"),
        "<spec><p>Hello from Spot!</p></spec>\n",
    )
    .unwrap();

    // 1. Account A logs in, creates a Spot repo, exports 0o600 access file, and publishes pkg 1.0.0.
    let out = run_vibe(
        settings_a.path(),
        &mock_path,
        &["tg", "login"],
        Some("+15551110001\n11111\n"),
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let access_file = scratch.path().join("demo.spot-access.json");
    let out = run_vibe(
        settings_a.path(),
        &mock_path,
        &[
            "tg",
            "spot",
            "create",
            "demo",
            "--kind",
            "private-channel",
            "--title",
            "Spot Demo",
            "--about",
            "Demo channel",
            "--export-access",
            access_file.to_str().unwrap(),
        ],
        None,
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(access_file.is_file());

    let out = run_vibe(
        settings_a.path(),
        &mock_path,
        &[
            "tg",
            "spot",
            "pkg",
            "publish",
            "demo",
            pkg_dir.to_str().unwrap(),
            "--description",
            "Initial demo release",
        ],
        None,
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("org.demo/spot-demo@1.0.0"));

    // 2. Account B logs in, imports access file, lists buffer, sets depth=0, and installs verified pkg.
    let out = run_vibe(
        settings_b.path(),
        &mock_path,
        &["tg", "login"],
        Some("+15551110002\n22222\n"),
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let out = run_vibe(
        settings_b.path(),
        &mock_path,
        &[
            "tg",
            "spot",
            "import",
            "demo",
            access_file.to_str().unwrap(),
            "--yes",
        ],
        None,
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let out = run_vibe(
        settings_b.path(),
        &mock_path,
        &["tg", "spot", "pkg", "list", "demo"],
        None,
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let listed = String::from_utf8_lossy(&out.stdout);
    assert!(
        listed.contains("org.demo/spot-demo@1.0.0"),
        "got:\n{listed}"
    );

    let out = run_vibe(
        settings_b.path(),
        &mock_path,
        &["tg", "spot", "set-depth", "demo", "0"],
        None,
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let dest = scratch.path().join("installed_v1");
    let out = run_vibe(
        settings_b.path(),
        &mock_path,
        &[
            "tg",
            "spot",
            "pkg",
            "install",
            "demo",
            "org.demo",
            "spot-demo",
            "1.0.0",
            "--to",
            dest.to_str().unwrap(),
        ],
        None,
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(dest.join("vibe.toml").is_file());
    assert!(dest.join("vibevm/vibespecs/common/HELLO.xml").is_file());

    // 3. Author removes coordinate from META index; Reader forgets locally without touching Telegram.
    let out = run_vibe(
        settings_a.path(),
        &mock_path,
        &[
            "tg",
            "spot",
            "pkg",
            "remove",
            "demo",
            "org.demo",
            "spot-demo",
            "1.0.0",
        ],
        None,
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let out = run_vibe(
        settings_b.path(),
        &mock_path,
        &["tg", "spot", "forget", "demo"],
        None,
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
