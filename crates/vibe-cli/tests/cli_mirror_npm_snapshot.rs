//! Mirror a verified platform tarball, then install without access to its origin.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[path = "cli_template_discovery_profiles/http.rs"]
mod http;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use common::{
    UserScratch,
    payload_mirror::{Fixture, PACKAGE, mirror, ok, refusal},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256, Sha512};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};
const URL: &str = "https://registry.npmjs.org/@s/child/-/child-2.0.0.tgz";
const META: &str = "/@s%2Fchild/2.0.0";
const FILE: &str = "/@s/child/-/child-2.0.0.tgz";
const MANIFEST: &str = r#"[package]
group='org.corp'
name='tool'
kind='app'
version='1.0.0'
template=true
[application]
id='tool'
[template.versions]
kind='npm'
package='@s/tool'
platform_packages={linux-x86_64='@s/child'}
[[installer_options]]
id='linux-x64'
name='Linux'
platform='linux'
platform_name='Linux'
arch='x86_64'
path_dirs=['bin']
[installer_options.installation]
type='tar_gz'
source='https://registry.npmjs.org/@s/child/-/child-{version}.tgz'
sha256='{meta.sha256_linux_x86_64}'
"#;
fn archive(dir: &Path) -> Vec<u8> {
    let bin = dir.join("bin");
    fs::create_dir(&bin).unwrap();
    fs::write(bin.join("tool"), "#!/bin/sh\nprintf 'verified\\n'\n").unwrap();
    fs::set_permissions(bin.join("tool"), fs::Permissions::from_mode(0o755)).unwrap();
    let out = dir.join("child.tgz");
    assert!(
        Command::new("tar")
            .arg("-czf")
            .arg(&out)
            .arg("-C")
            .arg(dir)
            .arg("bin")
            .status()
            .unwrap()
            .success()
    );
    fs::read(out).unwrap()
}
#[test]
fn verified_npm_bridge_refuses_changed_bytes_and_installs_offline() {
    let f = Fixture::new();
    fs::write(f.source().join(PACKAGE).join("v1.0.0/vibe.toml"), MANIFEST).unwrap();
    let server = http::Server::new();
    fs::write(
        f.root.path().join("remap.toml"),
        format!(
            "[[remap]]\nprefix='https://registry.npmjs.org/'\nurl='{}/'\n",
            server.base
        ),
    )
    .unwrap();
    let b = archive(f.root.path());
    let sri = |b: &[u8]| format!("sha512-{}", STANDARD.encode(Sha512::digest(b)));
    let hash = format!("{:x}", Sha256::digest(&b));
    let child = |integrity: Option<String>| {
        let mut record = json!({"name":"@s/child","version":"2.0.0","dist":{"tarball":URL,"shasum":"not-a-substitute"}});
        if let Some(i) = integrity {
            record["dist"]["integrity"] = json!(i);
        }
        server.put(META, 200, record.to_string(), None);
    };
    let fake = "f".repeat(64);
    let doc = json!({"versions":{"2.0.0":{"sha256_linux_x86_64":fake,"vibe_sha256":fake,"optionalDependencies":{"@s/child":"2.0.0"}},"3.0.0":{}},"dist-tags":{"latest":"3.0.0","corp":"2.0.0"}});
    server.put("/@s%2Ftool", 200, doc.to_string(), None);
    server.put(FILE, 200, &b, None);
    child(Some(sri(&b)));
    let cfg = f.one_version("2.0.0", None, "'linux-x64'");
    let run = |flags: &[&str]| mirror(&UserScratch::new(), &f, &cfg, flags);
    let dest = f.drop().join("org.corp/tool/2.0.0/child-2.0.0.tgz");
    let snapshot = f.target().join("_index/templates/org.corp/tool");
    ok(&run(&["--dry-run"]));
    assert!(!dest.exists() && !snapshot.exists());
    ok(&run(&[]));
    assert_eq!(fs::read(&dest).unwrap(), b);
    let env = fs::read(snapshot.join("versions.json")).unwrap();
    let rec = fs::read(snapshot.join("snapshot.toml")).unwrap();
    let snap: toml::Value = toml::from_str(std::str::from_utf8(&rec).unwrap()).unwrap();
    assert_eq!(
        snap["source"]["version_list_url"].as_str(),
        Some("https://registry.npmjs.org/@s%2Ftool")
    );
    let envelope: Value = serde_json::from_slice(&env).unwrap();
    let pack: Value = serde_json::from_str(envelope["document"].as_str().unwrap()).unwrap();
    assert_eq!(pack["versions"].as_object().unwrap().len(), 1);
    assert_eq!(pack["dist-tags"], json!({"corp":"2.0.0"}));
    assert_eq!(pack["versions"]["2.0.0"]["sha256_linux_x86_64"], hash);
    assert!(pack["versions"]["2.0.0"].get("vibe_sha256").is_none());
    let time = dest.metadata().unwrap().modified().unwrap();
    ok(&run(&[]));
    assert_eq!(dest.metadata().unwrap().modified().unwrap(), time);
    let untouched = || {
        assert_eq!(fs::read(snapshot.join("versions.json")).unwrap(), env);
        assert_eq!(fs::read(snapshot.join("snapshot.toml")).unwrap(), rec);
    };
    untouched();
    server.put(FILE, 200, "changed", None);
    assert!(refusal(&run(&[])).contains("SRI"));
    untouched();
    child(Some(sri(b"changed")));
    assert!(refusal(&run(&[])).contains("digest_mismatch"));
    untouched();
    child(None);
    assert!(refusal(&run(&[])).contains("integrity"));
    untouched();
    child(Some(sri(&b)));
    server.put(FILE, 200, &b, None);
    fs::write(&dest, b"human").unwrap();
    assert!(refusal(&run(&[])).contains("digest_mismatch"));
    assert_eq!(fs::read(&dest).unwrap(), b"human");
    untouched();
    fs::write(&dest, &b).unwrap();
    let before = server.hits();
    let user = UserScratch::new();
    f.configure_drop(&user);
    let closed = |args: &[&str]| {
        user.vibe()
            .current_dir(f.root.path())
            .env("HTTP_PROXY", "http://127.0.0.1:1")
            .env("HTTPS_PROXY", "http://127.0.0.1:1")
            .arg("--offline")
            .args(args)
            .arg("--registry")
            .arg(f.target())
            .output()
            .unwrap()
    };
    let report: Value = serde_json::from_str(&ok(&closed(&[
        "app",
        "versions",
        PACKAGE,
        "--in-drop",
        "--json",
    ])))
    .unwrap();
    assert_eq!(report["packages"][0]["versions"][0]["version"], "2.0.0");
    ok(&closed(&[
        "install",
        "-g",
        "org.corp/tool@=2.0.0",
        "--assume-yes",
    ]));
    let cmd = user
        .settings
        .join("opt/apps/tool/org.corp.tool@2.0.0/bin/tool");
    assert_eq!(ok(&Command::new(cmd).output().unwrap()).trim(), "verified");
    assert_eq!(before, server.hits());
}
