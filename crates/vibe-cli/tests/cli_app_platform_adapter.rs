//! A platform adapter end to end through the real `vibe` binary and a
//! local directory registry (PROP-075 `#PLATFORM-ADAPTER`): its install,
//! upgrade and detect verbs, and the refusal of an elevated verb run
//! without `--elevate`. Linux only, like its sibling suites: the fixture
//! registry writes linux installer options and the verbs are `/bin/sh`
//! recipes.

#![cfg(all(test, target_os = "linux"))]

mod common;

use std::fs;
use std::path::Path;

use common::app_registry::{AppRegistry, json, ok};

/// The package body: a payload and one public command.
const OPTION: &str = r#"
path_dirs = ['bin']
[[installer_options.steps]]
id='copy'
title='Copy payload'
kind='copy'
from='payload'
[[installer_options.launchers]]
id='main'
name='Osm'
executable='$app_bin/osm'
kind='command'
default=true
"#;

/// The adapter: `install` and `upgrade` need administrator rights,
/// `detect` does not.
const ADAPTER: &str = r#"[application]
id = "osmgr"

[[application.ecosystem]]
id = "os"
name = "system packages"
scope = "system"
elevated = ["install", "upgrade"]

[application.ecosystem.install]
id = "install"
title = "Install"
kind = "recipe"
script = "eco/install.sh"

[application.ecosystem.upgrade]
id = "upgrade"
title = "Upgrade"
kind = "recipe"
script = "eco/upgrade.sh"

[application.ecosystem.detect]
id = "detect"
title = "Detect"
kind = "recipe"
script = "eco/detect.sh"

"#;

/// A package-relative adapter script `eco/<name>.sh`.
fn recipe(root: &Path, name: &str, body: &str) {
    let dir = root.join("eco");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.sh"));
    fs::write(&path, format!("#!/bin/sh\nset -e\n{body}")).unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// `vibe app extras <verb> osmgr ...` with the fixture registry.
fn extras(r: &AppRegistry, verb: &str, args: &[&str]) -> std::process::Output {
    let registry = r.registry();
    let mut argv = vec!["app", "extras", verb, "osmgr"];
    argv.extend_from_slice(args);
    argv.extend_from_slice(&["--registry", registry.to_str().unwrap(), "--offline"]);
    r.vibe(&argv)
}

/// How many adapter work directories of the slot `vibe app work` lists.
fn runs(r: &AppRegistry) -> usize {
    json(&r.vibe(&["app", "work", "-g", "--json"]))["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| {
            entry["key"]
                .as_str()
                .unwrap()
                .starts_with("ecosystem:osmgr:")
        })
        .count()
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-075#PLATFORM-ADAPTER")]
fn a_platform_adapter_installs_upgrades_and_detects_and_refuses_elevation_without_consent() {
    let r = AppRegistry::new();
    let root = r.package("osmgr", "1.0.0", "osmgr", OPTION);
    let manifest = root.join("vibe.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    fs::write(
        &manifest,
        text.replace("[application]\nid = \"osmgr\"\n", ADAPTER),
    )
    .unwrap();
    r.script(&root, "osm", "osm-1.0.0");
    recipe(
        &root,
        "install",
        "for a in \"$@\"; do printf '%s\\n' \"$a\"; done > \"$HOME/install.argv\"\n",
    );
    recipe(
        &root,
        "upgrade",
        "printf '%s' \"$#\" > \"$HOME/upgrade.count\"\n",
    );
    recipe(&root, "detect", "exit 0\n");
    ok(&r.app(
        &["install", "-g"],
        "org.example/osmgr@1.0.0",
        &["--offline", "--unattended", "--json"],
    ));

    // (1) Without consent: refused by code, nothing ran, and no work
    // directory was opened (the gate runs before `record::open`).
    let before = runs(&r);
    let refused = extras(&r, "install", &["tool-a", "--json"]);
    assert!(!refused.status.success());
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&refused.stdout),
        String::from_utf8_lossy(&refused.stderr)
    );
    assert!(said.contains("ecosystem_elevation_required"), "{said}");
    assert!(!r.home().join("install.argv").exists());
    assert_eq!(runs(&r), before);

    // (2) With consent the verb runs over exactly the given items.
    let installed = json(&extras(&r, "install", &["tool-a", "--elevate", "--json"]));
    assert_eq!(installed["verb"], "install");
    assert_eq!(
        fs::read_to_string(r.home().join("install.argv")).unwrap(),
        "tool-a\n"
    );
    assert_eq!(runs(&r), before + 1);

    // (3) An upgrade with no items still runs, with an empty argv.
    json(&extras(&r, "upgrade", &["--elevate", "--json"]));
    assert_eq!(
        fs::read_to_string(r.home().join("upgrade.count")).unwrap(),
        "0"
    );

    // (4) `detect` is not elevated, so it needs no consent.
    let detected = json(&extras(&r, "detect", &["--json"]));
    assert_eq!(detected["verb"], "detect");
    assert_eq!(detected["adapters"][0]["outcome"], "done");
}
