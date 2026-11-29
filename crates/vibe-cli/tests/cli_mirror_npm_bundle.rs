//! Assemble from verified npm archives, then install from only the frozen mirror.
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
use std::{fs, io::Read, process::Command};
const ORIGIN: &str = "https://registry.npmjs.org";
const MANIFEST: &str = r#"[package]
group='org.corp'
name='tool'
kind='app'
version='0.1.0'
template=true
[application]
id='tool'
[template.versions]
kind='npm'
package='root-cli'
[[installer_options]]
id='linux-x64'
name='Linux'
platform='linux'
platform_name='Linux'
arch='x86_64'
[installer_options.npm_runtime]
step='unpack'
package='root-cli'
version='{version}'
node_range='>=22.0.0'
bundle=true
[[installer_options.steps]]
id='unpack'
title='Install bundle'
kind='archive'
format='tar_gz'
source='https://bundles.example.invalid/root-cli-{version}-linux.tgz'
sha256='{meta.bundle_sha256_linux_x86_64}'
needs=['network','command:node']
[[installer_options.launchers]]
id='main'
name='Tool'
kind='command'
executable='package/main.js'
default=true
[[installer_options.public_commands]]
name='tool'
launcher='main'
"#;
fn append<W: std::io::Write>(tar: &mut tar::Builder<W>, p: &str, bytes: &[u8], mode: u32) {
    let mut h = tar::Header::new_gnu();
    h.set_size(bytes.len() as u64);
    h.set_mode(mode);
    h.set_cksum();
    tar.append_data(&mut h, p, bytes).unwrap();
}
fn serve(s: &http::Server, name: &str, v: &str, mut pkg: Value, script: &str) {
    pkg["name"] = json!(name);
    pkg["version"] = json!(v);
    pkg["main"] = json!("main.js");
    pkg["scripts"] = json!({"postinstall":"exit 17"});
    let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(
        Vec::new(),
        flate2::Compression::default(),
    ));
    append(
        &mut tar,
        "package/package.json",
        pkg.to_string().as_bytes(),
        0o644,
    );
    append(&mut tar, "package/main.js", script.as_bytes(), 0o755);
    let b = tar.into_inner().unwrap().finish().unwrap();
    let path = format!("/{name}/{v}.tgz");
    pkg["dist"] = json!({"tarball":format!("{ORIGIN}{path}"),"integrity":format!("sha512-{}",STANDARD.encode(Sha512::digest(&b)))});
    s.put(&path, 200, &b, None);
    s.put(
        &format!("/{name}"),
        200,
        json!({"versions":{(v):pkg}}).to_string(),
        None,
    );
}
#[test]
fn deterministic_bundle_and_offline_install() {
    vibe_core::manifest::Manifest::parse_str(MANIFEST)
        .expect("the raw bundle template must enter the source catalog");
    let s = http::Server::new();
    serve(
        &s,
        "root-cli",
        "1.0.0",
        json!({"dependencies":{"dep-a":"^1.0.0"},"optionalDependencies":{"native-linux":"*","native-win":"*"},"engines":{"node":">=22.0.0"}}),
        "#!/usr/bin/env node\nconsole.log(require('dep-a')+require('native-linux'));\n",
    );
    serve(
        &s,
        "dep-a",
        "1.1.0",
        json!({"dependencies":{"dep-b":"1.2.0"}}),
        "module.exports=require('dep-b');",
    );
    serve(&s, "dep-b", "1.2.0", json!({}), "module.exports='offline';");
    serve(
        &s,
        "native-linux",
        "1.0.0",
        json!({"os":["linux"],"cpu":["x64"]}),
        "module.exports='-verified';",
    );
    serve(
        &s,
        "native-win",
        "1.0.0",
        json!({"os":["win32"]}),
        "throw Error();",
    );
    let mut previous = None;
    for _ in 0..2 {
        let f = Fixture::new();
        let path = f.source().join(PACKAGE).join("v1.0.0");
        let revision = path.with_file_name("v0.1.0");
        fs::rename(&path, &revision).unwrap();
        fs::write(revision.join("vibe.toml"), MANIFEST).unwrap();
        fs::write(
            f.root.path().join("remap.toml"),
            format!("[[remap]]\nprefix='{ORIGIN}/'\nurl='{}/'\n", s.base),
        )
        .unwrap();
        let cfg = f.one_version("1.0.0", None, "'linux-x64'");
        ok(&mirror(&UserScratch::new(), &f, &cfg, &[]));
        let bytes = fs::read(
            f.drop()
                .join(PACKAGE)
                .join("1.0.0/root-cli-1.0.0-linux.tgz"),
        )
        .unwrap();
        if let Some(prior) = &previous {
            assert_eq!(&bytes, prior);
        }
        let hash = format!("{:x}", Sha256::digest(&bytes));
        let env: Value = serde_json::from_slice(
            &fs::read(
                f.target()
                    .join("_index/templates")
                    .join(PACKAGE)
                    .join("versions.json"),
            )
            .unwrap(),
        )
        .unwrap();
        let doc: Value = serde_json::from_str(env["document"].as_str().unwrap()).unwrap();
        assert_eq!(doc["versions"]["1.0.0"]["bundle_sha256_linux_x86_64"], hash);
        let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(bytes.as_slice()));
        let mut desc = None;
        for e in tar.entries().unwrap() {
            let mut e = e.unwrap();
            if e.path_bytes().as_ref() == b"vibe-npm-bundle.json" {
                let mut buf = Vec::new();
                e.read_to_end(&mut buf).unwrap();
                desc = Some(serde_json::from_slice::<Value>(&buf).unwrap());
            }
        }
        let desc = desc.unwrap();
        assert_eq!(desc["packages"].as_array().unwrap().len(), 4);
        assert_eq!(desc["ignore_scripts"], true);
        let before = s.hits();
        let user = UserScratch::new();
        f.configure_drop(&user);
        ok(&user
            .vibe()
            .current_dir(f.root.path())
            .env("HTTP_PROXY", "http://127.0.0.1:1")
            .env("HTTPS_PROXY", "http://127.0.0.1:1")
            .args([
                "--offline",
                "install",
                "-g",
                "org.corp/tool@=1.0.0",
                "--assume-yes",
                "--registry",
            ])
            .arg(f.target())
            .output()
            .unwrap());
        let root = user.settings.join("opt/apps/tool/org.corp.tool@1.0.0");
        assert!(!root.join("node_modules/native-win").exists());
        assert_eq!(
            ok(&Command::new(root.join("package/main.js")).output().unwrap()).trim(),
            "offline-verified"
        );
        assert_eq!(before, s.hits());
        if previous.is_some() {
            s.put("/dep-b/1.2.0.tgz", 200, b"tampered", None);
            assert!(refusal(&mirror(&UserScratch::new(), &f, &cfg, &[])).contains("SRI"));
            assert_eq!(
                fs::read(
                    f.drop()
                        .join(PACKAGE)
                        .join("1.0.0/root-cli-1.0.0-linux.tgz")
                )
                .unwrap(),
                bytes
            );
        }
        previous = Some(bytes);
    }
}
