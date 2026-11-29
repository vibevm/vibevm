//! A selective physical drop handoff to a fresh offline home.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;
#[path = "cli_template_discovery_profiles/http.rs"]
mod http;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use common::{
    UserScratch,
    payload_mirror::{Fixture, mirror, ok, refusal},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha512};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
const ORIGIN: &str = "https://registry.npmjs.org";
const NATIVE: &str = r#"[package]
group='org.corp'
name='native-cli'
kind='app'
version='0.1.0'
template=true
[application]
id='native-cli'
[template.versions]
kind='npm'
package='@corp/native-cli'
platform_packages={linux-x86_64='@corp/native-linux-x64'}
[[installer_options]]
id='linux-x64'
name='Linux'
platform='linux'
platform_name='Linux'
arch='x86_64'
path_dirs=['bin']
[installer_options.installation]
type='tar_gz'
source='https://registry.npmjs.org/@corp/native-linux-x64/-/native-{version}.tgz'
sha256='{meta.sha256_linux_x86_64}'
"#;
const JS: &str = r#"[package]
group='org.corp'
name='js-cli'
kind='app'
version='0.1.0'
template=true
[application]
id='js-cli'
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
name='js-cli'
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

fn copy_tree(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for e in fs::read_dir(src).unwrap() {
        let e = e.unwrap();
        let target = dst.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_tree(&e.path(), &target)
        } else {
            assert!(e.file_type().unwrap().is_file());
            fs::copy(e.path(), target).unwrap();
        }
    }
}
fn configure(user: &UserScratch, drop: &Path) {
    fs::write(
        user.settings.join("config.toml"),
        format!(
            "[artifacts]\npackages='{}'\n[versions]\nselect='drop-only'\n",
            drop.display()
        ),
    )
    .unwrap();
}
fn offline(u: &UserScratch, zone: &Path, args: &[&str]) -> Output {
    let mut cmd = u.vibe();
    cmd.current_dir(zone)
        .env("HOME", &u.settings)
        .env("NO_PROXY", "")
        .env("no_proxy", "");
    for k in [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
    ] {
        cmd.env(k, "http://127.0.0.1:1");
    }
    cmd.arg("--offline")
        .args(args)
        .arg("--registry")
        .arg(zone.join("registry"))
        .output()
        .unwrap()
}
#[test]
fn isolated_corporate_drop_only_install() {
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

    let mut roots = json!({});
    for v in ["1.0.0", "2.0.0"] {
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(
            Vec::new(),
            flate2::Compression::default(),
        ));
        append(
            &mut tar,
            "bin/native-cli",
            format!("#!/bin/sh\necho verified-{v}\n").as_bytes(),
            0o755,
        );
        let b = tar.into_inner().unwrap().finish().unwrap();
        let path = format!("/@corp/native-linux-x64/-/native-{v}.tgz");
        let dist = json!({"tarball":format!("{ORIGIN}{path}"),"integrity":format!("sha512-{}",STANDARD.encode(Sha512::digest(&b)))});
        s.put(&path, 200, b, None);
        s.put(
            &format!("/@corp%2Fnative-linux-x64/{v}"),
            200,
            json!({"name":"@corp/native-linux-x64","version":v,"dist":dist}).to_string(),
            None,
        );
        roots[v] = json!({"optionalDependencies":{"@corp/native-linux-x64":v}});
    }
    s.put(
        "/@corp%2Fnative-cli",
        200,
        json!({"versions":roots}).to_string(),
        None,
    );
    let air = tempfile::tempdir().unwrap();
    let zone = air.path();
    let drop = zone.join("drop");
    {
        let f = Fixture::new();
        for (n, m) in [("native-cli", NATIVE), ("js-cli", JS)] {
            let dir = f.source().join(format!("org.corp/{n}/v0.1.0"));
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("vibe.toml"), m).unwrap();
        }
        fs::write(
            f.root.path().join("remap.toml"),
            format!("[[remap]]\nprefix='{ORIGIN}/'\nurl='{}/'\n", s.base),
        )
        .unwrap();
        let cfg=f.config(&format!("schema=1\n[[template]]\npackage='org.corp/native-cli'\nversions=['=1.0.0','=2.0.0']\npayloads=true\n[[template]]\npackage='org.corp/js-cli'\nversions=['=1.0.0']\npayloads=true\n[payloads]\ninto='{}'\n",f.drop().display()));
        ok(&mirror(&UserScratch::new(), &f, &cfg, &[]));
        assert!(
            f.drop()
                .join("org.corp/native-cli/2.0.0/native-2.0.0.tgz")
                .is_file()
        );
        copy_tree(&f.target(), &zone.join("registry"));
        for n in ["native-cli", "js-cli"] {
            let rel = format!("org.corp/{n}/1.0.0");
            copy_tree(&f.drop().join(&rel), &drop.join(rel));
        }
    }
    let before = s.hits();
    let u = UserScratch::new();
    configure(&u, &drop);
    for name in ["native-cli", "js-cli"] {
        let pkg = format!("org.corp/{name}");
        let listing = |flags: &[&str]| {
            let mut args = vec!["app", "versions", &pkg, "--json"];
            args.extend(flags);
            let doc: Value = serde_json::from_str(&ok(&offline(&u, zone, &args))).unwrap();
            doc["packages"][0]["versions"].as_array().unwrap().clone()
        };
        if name == "native-cli" {
            let all = listing(&["--all"]);
            assert_eq!(
                all.iter()
                    .map(|r| r["version"].as_str().unwrap())
                    .collect::<Vec<_>>(),
                ["2.0.0", "1.0.0"]
            );
        }
        let rows = listing(&["--in-drop"]);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["version"], "1.0.0");
        assert!(!rows[0]["drop"].as_array().unwrap().is_empty());
        ok(&offline(&u, zone, &["install", "-g", &pkg, "--assume-yes"]));
        let root = u
            .settings
            .join(format!("opt/apps/{name}/org.corp.{name}@1.0.0"));
        if name == "native-cli" {
            assert_eq!(
                ok(&Command::new(root.join("bin/native-cli")).output().unwrap()).trim(),
                "verified-1.0.0"
            );
        } else {
            for path in [
                "package/package.json",
                "node_modules/dep-a/package.json",
                "node_modules/dep-b/package.json",
                "node_modules/native-linux/package.json",
            ] {
                assert!(root.join(path).is_file(), "{path}");
            }
            assert!(!root.join("node_modules/native-win").exists());
            let descriptor: Value =
                serde_json::from_slice(&fs::read(root.join("vibe-npm-bundle.json")).unwrap())
                    .unwrap();
            assert_eq!(descriptor["ignore_scripts"], true);
            assert_eq!(descriptor["package"], "root-cli");
            assert_eq!(descriptor["version"], "1.0.0");
            assert_eq!(
                ok(&Command::new(root.join("package/main.js")).output().unwrap()).trim(),
                "offline-verified"
            );
        }
        assert_eq!(s.hits(), before);
    }
    let u = UserScratch::new();
    configure(&u, &drop);
    fs::write(
        drop.join("org.corp/js-cli/1.0.0/root-cli-1.0.0-linux.tgz"),
        b"tampered",
    )
    .unwrap();
    let err = refusal(&offline(
        &u,
        zone,
        &["install", "-g", "org.corp/js-cli", "--assume-yes"],
    ));
    assert_eq!(s.hits(), before);
    assert!(
        !u.settings
            .join("opt/apps/js-cli/org.corp.js-cli@1.0.0")
            .exists()
    );
    assert!(!u.settings.join("applications/index.json").exists());
    assert!(!u.settings.join("user-project/vibe.lock").exists());
    assert!(
        (err.contains("digest") || err.contains("sha256"))
            && (err.contains("mismatch") || err.contains("does not match")),
        "{err}"
    );
}
