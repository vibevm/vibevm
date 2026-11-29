//! A produced version whose installer reads a file from the Git revision.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
use common::app_registry::{AppRegistry, failed, json, ok};
use common::http_dir::DirectoryServer;
use common::org_host::git;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use vibe_index::cli::{add, alias, init};

const PACKAGE: &str = "org.vibevm.nvm/nvm";
const MANIFEST: &str = r#"[package]
group = 'org.vibevm.nvm'
name = 'nvm'
kind = 'app'
version = '1.0.1'
template = true
[application]
id = 'nvm'
[template.versions]
kind = 'list'
[[template.versions.item]]
version = '0.41.0'
[[installer_options]]
id = 'linux'
name = 'Linux'
platform = 'linux'
platform_name = 'Linux'
arch = 'x86_64'
[[installer_options.steps]]
id = 'place'
title = 'Install shell function'
kind = 'copy'
from = 'nvm.sh'
to = 'nvm.sh'
"#;

fn publish(root: &Path, base: &str) {
    let work = root.join("work");
    fs::create_dir(&work).unwrap();
    fs::write(work.join("vibe.toml"), MANIFEST).unwrap();
    fs::write(
        work.join("nvm.sh"),
        "nvm() { if [ \"$1\" = --version ]; then echo 0.41.0; fi; }\n",
    )
    .unwrap();
    git(&work, &["init", "-q", "-b", "main"]);
    git(&work, &["add", "vibe.toml", "nvm.sh"]);
    git(&work, &["commit", "-qm", "template revision"]);
    git(&work, &["tag", "v1.0.1"]);
    let repo = "org/org.vibevm.nvm.nvm.git";
    git(root, &["clone", "--bare", "work", repo]);
    git(&root.join(repo), &["update-server-info"]);
    let index = root.join("index");
    init::run(init::Args {
        data_dir: index.clone(),
        registry: "fixture".into(),
        registry_url: format!("{base}/org"),
        naming: "fqdn".into(),
        force: false,
    })
    .unwrap();
    add::add(add::Args {
        data_dir: index.clone(),
        manifest: work.join("vibe.toml"),
        repo_url: Some(format!("{base}/{repo}")),
        r#ref: None,
        commit: Some(git(&work, &["rev-parse", "HEAD"])),
    })
    .unwrap();
    alias::run(alias::Args {
        data_dir: index,
        action: alias::Action::Add {
            alias: "nvm".into(),
            target: PACKAGE.into(),
            replace: false,
        },
    })
    .unwrap();
}

fn user(base: &str) -> AppRegistry {
    let fixture = AppRegistry::new();
    fs::write(
        fixture.settings().join("registry.toml"),
        format!("[[registry]]\nname='fixture'\nurl='{base}/org'\nindex_url='{base}/index'\n"),
    )
    .unwrap();
    fixture
}

fn install(user: &AppRegistry, name: &str, flag: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vibe"))
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("HOME", user.home())
        .env("VIBE_SETTINGS", user.settings())
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .current_dir(user.root.path())
        .args([
            "install",
            "-g",
            name,
            flag,
            "--exclude-hosting",
            "host:127.0.0.2",
        ])
        .output()
        .unwrap()
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-075#TEMPLATE-IN-A-REPO")]
fn controlled_http_templates_plan_and_install_package_relative_payloads() {
    let site = tempfile::tempdir().unwrap();
    let server = DirectoryServer::new(site.path().into());
    publish(site.path(), &server.url);
    let preview = user(&server.url);
    let plan = ok(&install(&preview, PACKAGE, "--plan-only"));
    assert!(plan.contains("0.41.0") && !plan.contains("1.0.1"), "{plan}");
    let inventory = json(&preview.vibe(&["app", "list", "-g", "--json"]));
    assert!(
        inventory["installations"].as_array().unwrap().is_empty(),
        "{inventory}"
    );
    assert!(!preview.settings().join("cache/store").exists());
    for name in [PACKAGE, "nvm"] {
        let fixture = user(&server.url);
        ok(&install(&fixture, name, "--assume-yes"));
        let row = fixture.listed("org.vibevm.nvm/nvm@0.41.0");
        let app_root = row["app_root"].as_str().unwrap();
        let version = Command::new("/bin/sh")
            .env_clear()
            .args(["-c", ". \"$1/nvm.sh\" && nvm --version", "_", app_root])
            .output()
            .unwrap();
        assert_eq!(ok(&version).trim(), "0.41.0");
    }
    fs::rename(site.path().join("org"), site.path().join("unavailable")).unwrap();
    let reason = failed(&install(&user(&server.url), PACKAGE, "--plan-only"));
    assert!(!reason.contains("legacy publication"), "{reason}");
    assert!(
        reason.contains("v1.0.1") || reason.contains("revision 1.0.1"),
        "{reason}"
    );
    assert!(
        reason.contains("fetch") || reason.contains("read"),
        "{reason}"
    );
}
