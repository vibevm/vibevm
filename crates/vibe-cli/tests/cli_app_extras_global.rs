//! Global packages of a runtime's own ecosystem through the real `vibe` binary (PROP-075 `#SLOT-EXTRAS`): an install of named items, and the home-wide listing.

#![cfg(all(test, target_os = "linux"))]

mod common;

use common::app_registry::{AppRegistry, json, ok};
use std::fs;
use std::path::{Path, PathBuf};

fn option_body() -> &'static str {
    r#"
path_dirs = ['bin']
[[installer_options.steps]]
id='copy'
title='Copy payload'
kind='copy'
from='payload'
"#
}

fn verb_script(root: &Path, name: &str, body: &str) {
    let dir = root.join("eco");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.sh"));
    fs::write(&path, format!("#!/bin/sh\nset -e\n{body}")).unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn isolated_vibe(r: &AppRegistry, args: &[&str]) -> std::process::Output {
    r.user
        .vibe()
        .current_dir(r.root.path())
        .env("HOME", r.home())
        .env("USERPROFILE", r.home())
        .env("VIBE_SETTINGS", r.settings())
        .env_remove("VIBE_AGENT_COMMAND")
        .env_remove("VIBE_AGENT_ARGS")
        .env_remove("VIBE_INVOKED_BY")
        .env_remove("VIBE_APP_USE")
        .args(args)
        .output()
        .unwrap()
}

fn extras(r: &AppRegistry, verb: &str, args: &[&str]) -> std::process::Output {
    let registry = r.registry();
    let mut argv = vec!["app", "extras", verb, "runtime"];
    argv.extend_from_slice(args);
    argv.extend_from_slice(&["--registry", registry.to_str().unwrap(), "--offline"]);
    isolated_vibe(r, &argv)
}

fn runtime(r: &AppRegistry, version: &str) -> PathBuf {
    let root = r.package("runtime", version, "runtime", option_body());
    let manifest = root.join("vibe.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    let mut declared = String::from(
        "[application]\nid = \"runtime\"\n\n[[application.ecosystem]]\n\
         id = \"npm\"\nname = \"npm packages\"\nmigration = false\n\n",
    );
    for verb in ["install", "list", "remove"] {
        declared.push_str(&format!(
            "[application.ecosystem.{verb}]\nid = \"{verb}\"\ntitle = \"Verb {verb}\"\n\
             kind = \"recipe\"\nscript = \"eco/{verb}.sh\"\n\n"
        ));
    }
    fs::write(
        &manifest,
        text.replace("[application]\nid = \"runtime\"\n", &declared),
    )
    .unwrap();
    // option_body()'s copy step needs payload/, which this creates.
    r.script(&root, "rt", &format!("rt-{version}"));
    verb_script(
        &root,
        "install",
        "for a in \"$@\"; do printf '%s\\n' \"$a\" >> \"$HOME/install.argv\"; \
         printf '%s\\n' \"$a\" >> \"$HOME/installed\"; done\n",
    );
    verb_script(
        &root,
        "list",
        "if [ -f \"$HOME/installed\" ]; then cp \"$HOME/installed\" \"$VIBE_ECOSYSTEM_LIST\"; fi\n",
    );
    verb_script(&root, "remove", "exit 0\n");
    root
}

fn install(r: &AppRegistry, version: &str) {
    ok(&r.app(
        &["install", "-g"],
        &format!("org.example/runtime@{version}"),
        &["--offline", "--unattended", "--json"],
    ));
}

fn npm<'a>(document: &'a serde_json::Value, rows: &str) -> &'a serde_json::Value {
    document[rows]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == "npm")
        .expect("npm adapter")
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-075#SLOT-EXTRAS")]
fn an_explicit_install_runs_the_install_verb_with_exactly_those_items() {
    let r = AppRegistry::new();
    let root = runtime(&r, "1.0.0");
    install(&r, "1.0.0");
    let document = json(&extras(&r, "install", &["typescript", "pnpm@9", "--json"]));
    assert_eq!(document["protocol"], "vibe-app-ecosystem/1");
    assert_eq!(document["verb"], "install");
    assert_eq!(document["ok"], true);
    let row = npm(&document, "adapters");
    let items = serde_json::json!(["typescript", "pnpm@9"]);
    assert_eq!(row["outcome"], "done");
    assert_eq!(row["items"], items);
    assert_eq!(
        fs::read_to_string(r.home().join("install.argv")).unwrap(),
        "typescript\npnpm@9\n"
    );
    let listing = json(&extras(&r, "list", &["--json"]));
    let row = npm(&listing, "ecosystems");
    assert!(row.get("applied").is_none(), "{row}");
    assert_eq!(row["observed"], items);
    assert!(
        !fs::read_to_string(r.settings().join("config.toml"))
            .unwrap_or_default()
            .contains("typescript")
    );

    verb_script(&root, "install", "exit 3\n");
    let failed = extras(&r, "install", &["eslint", "--json"]);
    assert_eq!(failed.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&failed.stdout).unwrap();
    let row = npm(&report, "adapters");
    assert_eq!(row["outcome"], "failed");
    assert_eq!(
        row["retry"],
        "vibe app extras install runtime --ecosystem npm eslint"
    );
}
