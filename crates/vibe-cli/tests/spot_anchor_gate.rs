//! Check Spot compatibility against a file-backed catalog through the public CLI.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-PUBLISH-GATE");

use serde_json::{Value, json};
use std::{fs, path::Path, process::Output};
use vibe_publish::compat::inventory;
use vibe_registry::spot::transport::{FaultKind, FaultRule, FileMockTelegramTransport};
use vibe_test_support::UserScratch;

const DOC: &str = "vibevm/vibespecs/D.xml";
fn document(section: &str) -> String {
    format!(r#"<spec xmlns="https://vibevm.org/spec/1"><{section} title="Anchor"/></spec>"#)
}
fn package(dir: &Path, version: &str, section: &str) {
    fs::create_dir_all(dir.join(DOC).parent().unwrap()).unwrap();
    fs::write(dir.join(DOC), document(section)).unwrap();
    fs::write(dir.join("vibe.toml"), format!("[package]\ngroup='org.acme'\nname='auth'\nversion='{version}'\nkind='flow'\nlicense='UPL-1.0'\ndescription='fixture'\n")).unwrap();
}
fn ok(out: Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}
fn remote(mock: &FileMockTelegramTransport) -> Value {
    mock.with_state(|s| {
        let state = serde_json::to_value(s).unwrap();
        json!([state["peers"], state["documents_b64"], state["next_seq"]])
    })
    .unwrap()
}

// A write lease makes the CLI's read-only open of the release notes wait. It
// happens after compatibility inspection and before packaging for transport.
// The separate process owns the lease and its signal handling, not the test runner.
#[cfg(target_os = "linux")]
fn change_at_caption_read(notes: &Path, doc: &Path) -> std::process::Child {
    use std::{
        io::{BufRead, BufReader},
        process::{Command, Stdio},
    };
    let mut child = Command::new("python3")
        .args([
            "-I",
            "-c",
            r#"
import fcntl, os, signal, sys
signal.pthread_sigmask(signal.SIG_BLOCK, {signal.SIGIO})
with open(sys.argv[1], 'r+') as notes:
    fcntl.fcntl(notes, fcntl.F_SETOWN, os.getpid())
    fcntl.fcntl(notes, fcntl.F_SETLEASE, fcntl.F_WRLCK)
    print('ready', flush=True)
    if signal.sigtimedwait({signal.SIGIO}, 15) is None:
        sys.exit('CLI never opened release notes')
    with open(sys.argv[2], 'w') as doc:
        doc.write(sys.argv[3])
    fcntl.fcntl(notes, fcntl.F_SETLEASE, fcntl.F_UNLCK)
"#,
        ])
        .arg(notes)
        .arg(doc)
        .arg(document("Changed"))
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut ready = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut ready)
        .unwrap();
    assert_eq!(ready.trim(), "ready");
    child
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-PUBLISH-GATE")]
fn spot_anchor_lookup_is_not_absence() {
    let root = tempfile::tempdir().unwrap();
    let user = UserScratch::new();
    let mock = FileMockTelegramTransport::new(root.path().join("mock.json"));
    mock.with_state(|s| s.add_user("author", "+501", "Author", "111", None))
        .unwrap();
    let run = |args: &[&str], input: &str| {
        user.vibe()
            .current_dir(root.path())
            .env("HOME", &user.settings)
            .env("VIBE_SPOT_MOCK_STATE", mock.path())
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .args(args)
            .write_stdin(input.as_bytes())
            .output()
            .unwrap()
    };
    ok(run(
        &["tg", "login", "--no-keyring", "--json"],
        "+501\n111\n",
    ));
    ok(run(
        &[
            "registry", "spot", "create", "demo", "--title", "Anchor", "--plain", "--json",
        ],
        "",
    ));
    let publish = |flags: &[&str]| {
        let mut args = vec!["registry", "publish", "pkg", "--registry", "demo", "--json"];
        args.extend_from_slice(flags);
        run(&args, "")
    };
    let pkg = root.path().join("pkg");
    package(&pkg, "1.0.0", "Old");
    let empty = remote(&mock);
    assert!(ok(publish(&["--dry-run"])).get("anchor_compat").is_none());
    assert_eq!(empty, remote(&mock));
    ok(publish(&[]));
    package(&pkg, "1.1.0", "New");
    let expected = inventory(&pkg).unwrap();
    let first = remote(&mock);
    let refused = publish(&[]);
    assert!(!refused.status.success());
    let report: Value = serde_json::from_slice(&refused.stdout).unwrap();
    let report = &report["anchor_compat"];
    assert_eq!(report["baseline"], "org.acme/auth@1.0.0");
    assert_eq!(report["candidate"], "org.acme/auth@1.1.0");
    assert!(
        report["anchors"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["anchor"].as_str().unwrap().ends_with("#Old")
                && r["classification"] == "removed-without-tombstone")
    );
    assert_eq!(first, remote(&mock));
    let missing = |out: Output| {
        assert!(!out.status.success());
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("replay-target-not-found"), "{err}");
        assert!(!err.contains("anchor-compat:"));
        assert!(!String::from_utf8_lossy(&out.stdout).contains("anchor_compat"));
        assert_eq!(first, remote(&mock));
    };
    mock.with_state(|s| {
        s.push_fault(FaultRule {
            user_id: None,
            op: "download_document".into(),
            kind: FaultKind::Disconnected,
        })
    })
    .unwrap();
    missing(publish(&["--allow-breaking-anchors"]));
    missing(publish(&[
        "--dry-run",
        "--offline",
        "--allow-breaking-anchors",
    ]));
    assert_eq!(
        &ok(publish(&["--dry-run", "--allow-breaking-anchors"]))["anchor_compat"],
        report
    );
    assert_eq!(first, remote(&mock));
    let notes = root.path().join("notes.md");
    fs::write(&notes, "Release notes").unwrap();
    #[cfg(target_os = "linux")]
    let mut changer = change_at_caption_read(&notes, &pkg.join(DOC));
    let sent = ok(publish(&[
        "--allow-breaking-anchors",
        "--message-file",
        "notes.md",
    ]));
    #[cfg(target_os = "linux")]
    {
        assert!(changer.wait().unwrap().success());
        assert_ne!(expected.anchors, inventory(&pkg).unwrap().anchors);
    }
    assert_eq!(&sent["anchor_compat"], report);
    let installed = run(
        &[
            "registry",
            "spot",
            "pkg",
            "install",
            "demo",
            "org.acme/auth@1.1.0",
            "--to",
            "recovered",
        ],
        "",
    );
    assert!(
        installed.status.success(),
        "{}",
        String::from_utf8_lossy(&installed.stderr)
    );
    let dest = root.path().join("recovered");
    assert_eq!(fs::read_to_string(dest.join(DOC)).unwrap(), document("New"));
    assert_eq!(inventory(&dest).unwrap().anchors, expected.anchors);
}
