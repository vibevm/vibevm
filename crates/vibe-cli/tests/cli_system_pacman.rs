#![cfg(all(test, target_os = "linux"))]
//! Exercise the shipped system adapter through a local registry and a scratch pacman database.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-075#PLATFORM-ADAPTER");
mod common;

use common::app_registry::{AppRegistry, json, ok};
use serde_json::{Value, json};
use std::{
    ffi::OsStr,
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::{Command, Output},
};

const FAKE_PACMAN: &str = r#"#!/bin/sh
set -eu
printf '%s\n' "$*" >> "$FAKE_PACMAN_LOG"
case "${1-}" in
    -V) printf 'Pacman v7.0.0 (fake)\n' ;;
    -Qqe) cat "$FAKE_PACMAN_DB" ;;
    -S|-Rs)
        verb=$1; shift
        while [ "$#" -gt 0 ] && [ "$1" != -- ]; do shift; done
        [ "$#" -gt 0 ] || exit 2
        shift
        for item in "$@"; do
            if [ "$verb" = -S ]; then
                grep -Fxq -- "$item" "$FAKE_PACMAN_DB" || printf '%s\n' "$item" >> "$FAKE_PACMAN_DB"
            else
                grep -Fxv -- "$item" "$FAKE_PACMAN_DB" > "$FAKE_PACMAN_DB.next" || [ "$?" -eq 1 ]
                mv "$FAKE_PACMAN_DB.next" "$FAKE_PACMAN_DB"
            fi
        done ;;
    -Syu) exit 0 ;;
    *) exit 2 ;;
esac
"#;

const FAKE_SUDO: &str = r#"#!/bin/sh
set -eu
[ "$1" = -n ] && [ "$2" = -- ] && [ "$3" = pacman ] || exit 2
shift 2
exec "$@"
"#;

fn install_adapter() -> AppRegistry {
    let r = AppRegistry::new();
    let slot = "org.vibevm.system/pacman/v1.0.0";
    common::copy_tree(
        &common::workspace_root().join("vibevm/vibepacks").join(slot),
        &r.registry().join(slot),
    );
    ok(&r.app(
        &["install", "-g"],
        "org.vibevm.system/pacman@1.0.0",
        &["--offline", "--unattended", "--json"],
    ));
    r
}

/// The test PATH contains no real package manager or elevation program.
fn fake_bin(r: &AppRegistry, database: &str) -> PathBuf {
    let dir = r.root.path().join("fakebin");
    fs::create_dir(&dir).unwrap();
    for (name, script) in [("pacman", FAKE_PACMAN), ("sudo", FAKE_SUDO)] {
        let path = dir.join(name);
        fs::write(&path, script).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    for utility in ["id", "cat", "grep", "mv", "sh"] {
        symlink(Path::new("/usr/bin").join(utility), dir.join(utility)).unwrap();
    }
    fs::write(r.root.path().join("pacman.db"), database).unwrap();
    dir
}

fn extras(r: &AppRegistry, path: &OsStr, verb: &str, args: &[&str]) -> Output {
    r.user
        .vibe()
        .current_dir(r.root.path())
        .env("HOME", r.home())
        .env("PATH", path)
        .env("FAKE_PACMAN_LOG", r.root.path().join("pacman.log"))
        .env("FAKE_PACMAN_DB", r.root.path().join("pacman.db"))
        .args(["app", "extras", verb, "pacman"])
        .args(args)
        .args(["--ecosystem", "pacman", "--registry"])
        .arg(r.registry())
        .args(["--offline", "--json"])
        .output()
        .unwrap()
}

/// Return the data reported by the selected ecosystem (list) or adapter (other verbs).
fn row<'a>(doc: &'a Value, key: &str) -> &'a Value {
    doc[key]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "pacman")
        .unwrap()
}

fn observed(r: &AppRegistry, path: &OsStr) -> Value {
    let doc = json(&extras(r, path, "list", &[]));
    assert_eq!(doc["protocol"], "vibe-app-extras/1");
    row(&doc, "ecosystems")["observed"].clone()
}

fn assert_done(out: &Output, verb: &str) {
    let doc = json(out);
    assert_eq!(doc["protocol"], "vibe-app-ecosystem/1");
    assert_eq!(doc["verb"], verb);
    assert_eq!(row(&doc, "adapters")["outcome"], "done");
}

fn pacman_calls(r: &AppRegistry) -> Vec<String> {
    match fs::read_to_string(r.root.path().join("pacman.log")) {
        Ok(text) => text.lines().map(str::to_owned).collect(),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(err) => panic!("reading fake pacman log: {err}"),
    }
}

#[test]
fn list_reports_what_pacman_lists_as_explicitly_installed() {
    let r = install_adapter();
    let bin = fake_bin(&r, "base\njq\n");
    assert_eq!(observed(&r, bin.as_os_str()), json!(["base", "jq"]));
    assert!(pacman_calls(&r).iter().any(|c| c == "-Qqe"));
}

#[test]
fn detect_reports_presence_and_fails_where_no_pacman_runs() {
    let r = install_adapter();
    let bin = fake_bin(&r, "base\n");
    assert_done(&extras(&r, bin.as_os_str(), "detect", &[]), "detect");
    assert!(pacman_calls(&r).iter().any(|c| c == "-V"));
    let empty = r.root.path().join("empty");
    fs::create_dir(&empty).unwrap();
    let missing = extras(&r, empty.as_os_str(), "detect", &[]);
    assert!(
        !missing.status.success(),
        "unexpected success: {}",
        String::from_utf8_lossy(&missing.stdout)
    );
}

#[test]
fn live_pacman_list_matches_pacman_qqe() {
    if std::env::var("VIBE_LIVE_PACMAN").as_deref() != Ok("1") {
        eprintln!("skipped: set VIBE_LIVE_PACMAN=1 on an Arch machine to run it");
        return;
    }
    let r = install_adapter();
    let listed = Command::new("pacman").arg("-Qqe").output().unwrap();
    let mut expected: Vec<_> = ok(&listed)
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    expected.sort();
    assert_eq!(
        observed(&r, &std::env::var_os("PATH").unwrap()),
        json!(expected)
    );
}

#[test]
fn install_hands_the_items_to_pacman_sync() {
    let r = install_adapter();
    let bin = fake_bin(&r, "base\n");
    assert_done(
        &extras(
            &r,
            bin.as_os_str(),
            "install",
            &["jq", "ripgrep", "--elevate"],
        ),
        "install",
    );
    assert!(
        pacman_calls(&r)
            .iter()
            .any(|c| c == "-S --needed --noconfirm -- jq ripgrep")
    );
    assert_eq!(
        observed(&r, bin.as_os_str()),
        json!(["base", "jq", "ripgrep"])
    );
}

#[test]
fn remove_hands_the_items_to_pacman_remove() {
    let r = install_adapter();
    let bin = fake_bin(&r, "base\njq\n");
    assert_done(
        &extras(&r, bin.as_os_str(), "remove", &["jq", "--elevate"]),
        "remove",
    );
    assert!(
        pacman_calls(&r)
            .iter()
            .any(|c| c == "-Rs --noconfirm -- jq")
    );
    assert_eq!(observed(&r, bin.as_os_str()), json!(["base"]));
}

#[test]
fn upgrade_runs_a_full_system_upgrade() {
    let r = install_adapter();
    let bin = fake_bin(&r, "base\n");
    assert_done(
        &extras(&r, bin.as_os_str(), "upgrade", &["--elevate"]),
        "upgrade",
    );
    assert!(pacman_calls(&r).iter().any(|c| c == "-Syu --noconfirm"));
}

#[test]
fn install_without_privilege_consent_refuses_and_changes_nothing() {
    let r = install_adapter();
    let bin = fake_bin(&r, "base\n");
    let out = extras(&r, bin.as_os_str(), "install", &["jq"]);
    assert!(!out.status.success());
    let message = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        message.contains("ecosystem_elevation_required"),
        "{message}"
    );
    assert!(!pacman_calls(&r).iter().any(|c| c.starts_with("-S")));
    assert_eq!(
        fs::read_to_string(r.root.path().join("pacman.db")).unwrap(),
        "base\n"
    );
}
