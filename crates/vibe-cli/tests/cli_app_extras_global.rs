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

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-075#SLOT-EXTRAS")]
fn the_home_listing_shows_every_runtimes_global_packages_in_one_document() {
    let r = AppRegistry::new();
    let root = runtime(&r, "1.0.0");
    let manifest = root.join("vibe.toml");
    let mut text = fs::read_to_string(&manifest).unwrap();
    for verb in ["upgrade", "detect"] {
        text.push_str(&format!("\n[application.ecosystem.{verb}]\nid='{verb}'\ntitle='{verb}'\nkind='recipe'\nscript='eco/{verb}.sh'\n"));
        verb_script(&root, verb, "exit 0\n");
    }
    text.push_str("\n[[application.ecosystem]]\nid='os'\nname='system packages'\nscope='system'\n[application.ecosystem.install]\nid='os-install'\ntitle='Install'\nkind='recipe'\nscript='eco/install.sh'\n");
    fs::write(manifest, text).unwrap();
    install(&r, "1.0.0");
    let plain = r.package("plain", "1.0.0", "plain", option_body());
    r.script(&plain, "pl", "pl-1.0.0");
    ok(&r.app(
        &["install", "-g"],
        "org.example/plain@1.0.0",
        &["--offline", "--unattended", "--json"],
    ));
    fs::write(r.home().join("installed"), "typescript@5.6.3\n").unwrap();
    let registry = r.registry();
    let registry = registry.to_str().unwrap();
    let document = json(&r.vibe(&[
        "app",
        "extras",
        "list",
        "--registry",
        registry,
        "--offline",
        "--json",
    ]));
    assert_eq!(document["protocol"], "vibe-app-packages/1");
    let rows = document["managers"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{document}");
    let row = &rows[0];
    assert_eq!(row["kind"], "runtime");
    assert_eq!(row["slot"], "runtime");
    assert_eq!(row["version"], "1.0.0");
    assert_eq!(row["ecosystem"], "npm");
    assert_eq!(
        row["verbs"],
        serde_json::json!(["install", "list", "remove", "upgrade", "detect"])
    );
    assert_eq!(row["items"], serde_json::json!(["typescript@5.6.3"]));
    assert!(row.get("unobserved").is_none());
    assert!(document.get("notices").is_none());
    let refused = r.vibe(&[
        "app",
        "extras",
        "list",
        "--no-extras",
        "--registry",
        registry,
        "--offline",
    ]);
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("name the slot"));
}
