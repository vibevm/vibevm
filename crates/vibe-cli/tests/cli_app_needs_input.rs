//! Closed-stdin refusals (PROP-065 `#needs-input-envelope` and `#attended`).
#![cfg(target_os = "linux")]

mod common;

use common::app_registry::{AppRegistry, ok};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Output;

const NAME: &str = "org.example/asker";

fn asker(apps: &AppRegistry) {
    let package = apps.package(
        "asker",
        "1.0.0",
        "asker",
        &format!(
            r#"
[installer_options.license]
file = "LICENSE.txt"
name = "Asker License 1.0"

[[installer_options.parameters]]
id = "port"
name = "Port"
type = "integer"
required = true

[[installer_options.steps]]
id = "place"
title = "Place"
kind = "copy"
from = "payload"

[[installer_options.launchers]]
id = "main"
name = "Asker"
executable = "$app_bin/asker"
kind = "command"

[[installer_options]]
id = "alt"
name = "Alt"
platform = "linux"
platform_name = "Linux"
arch = "{arch}"

[[installer_options.parameters]]
id = "token"
name = "Token"
type = "string"
required = true
secret = true

[[installer_options.steps]]
id = "place"
title = "Place"
kind = "copy"
from = "payload"

[[installer_options.launchers]]
id = "main"
name = "Asker"
executable = "$app_bin/asker"
kind = "command"
"#,
            arch = std::env::consts::ARCH
        ),
    );
    apps.script(&package, "asker", "ASKER");
    fs::write(package.join("LICENSE.txt"), "Be kind.\n").unwrap();
}

fn refused(output: &Output) -> (Option<i32>, Value) {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let envelope = stderr
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|value| value["ok"] == false)
        .unwrap_or_else(|| panic!("no error envelope in: {stderr}"));
    (output.status.code(), envelope)
}

fn home(apps: &AppRegistry) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(dir: &Path, root: &Path, files: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            if entry.file_name() == ".mutation.lock" {
                continue;
            }
            let path = entry.path();
            let meta = fs::symlink_metadata(&path).unwrap();
            if meta.is_dir() {
                walk(&path, root, files);
                continue;
            }
            let bytes = if meta.is_symlink() {
                fs::read_link(&path)
                    .unwrap()
                    .as_os_str()
                    .as_bytes()
                    .to_vec()
            } else {
                fs::read(&path).unwrap()
            };
            files.insert(path.strip_prefix(root).unwrap().to_path_buf(), bytes);
        }
    }
    let mut files = BTreeMap::new();
    if apps.settings().try_exists().unwrap() {
        walk(apps.settings(), apps.settings(), &mut files);
    }
    files
}

#[test]
fn every_missing_answer_refuses_with_its_flag_and_leaves_the_home() {
    let apps = AppRegistry::new();
    asker(&apps);
    let check = |verb: &[&str], extra: &[&str], code: &str, missing: Value| {
        let before = home(&apps);
        let (exit, envelope) = refused(&apps.app(verb, NAME, extra));
        assert_eq!(exit, Some(2), "{envelope}");
        assert_eq!(envelope["code"], code, "{envelope}");
        assert_eq!(envelope["error_kind"], "needs_input", "{envelope}");
        assert_eq!(envelope["missing"], missing, "{envelope}");
        assert_eq!(before, home(&apps), "settings changed on {code}");
    };
    let install = &["install", "-g"];
    check(
        install,
        &["--json"],
        "selection_required",
        json!([{"kind":"option","id":"installer","flag":"--installer"}]),
    );
    check(
        install,
        &["--installer", "main", "--json"],
        "license_required",
        json!([{"kind":"license","id":"Asker License 1.0","flag":"--accept-license"}]),
    );
    check(
        install,
        &["--installer", "main", "--accept-license", "--json"],
        "parameter_invalid",
        json!([{"kind":"parameter","id":"port","flag":"--set port=VALUE"}]),
    );
    ok(&apps.app(
        install,
        NAME,
        &[
            "--installer",
            "main",
            "--accept-license",
            "--set",
            "port=8080",
            "--json",
        ],
    ));
    check(
        &["app", "modify"],
        &["--installer", "alt", "--json"],
        "parameter_invalid",
        json!([{"kind":"secret","id":"token","flag":"--set token=VALUE"}]),
    );
}
