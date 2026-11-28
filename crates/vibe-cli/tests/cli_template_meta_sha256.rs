//! Install indexed template versions against their own archive digests.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod common;

use common::app_registry::{AppRegistry, failed, ok};
use common::http_dir::DirectoryServer;
use common::org_host::git;
use sha2::{Digest, Sha256};
use std::{fs, path::Path, process::Command};
use vibe_index::cli::{add, init, verify};

const ORIGIN: &str = "https://dist.example.invalid/";

fn payload(root: &Path, version: &str) -> String {
    let dist = root.join("dist");
    fs::create_dir_all(dist.join("bin")).unwrap();
    fs::write(dist.join("bin/marker"), version).unwrap();
    let archive = dist.join(format!("tool-{version}.tgz"));
    assert!(
        Command::new("tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(&dist)
            .arg("bin")
            .status()
            .unwrap()
            .success()
    );
    format!("{:x}", Sha256::digest(fs::read(archive).unwrap()))
}

fn publish(root: &Path, base: &str, name: &str, section: &str, digest: &str) {
    let work = root.join(name);
    fs::create_dir(&work).unwrap();
    let template = !section.is_empty();
    let revision = if template { "0.1.0" } else { "1.0.0" };
    let version = if template { "{version}" } else { revision };
    let manifest = work.join("vibe.toml");
    fs::write(&manifest, format!("[package]\ngroup='org.example'\nname='{name}'\nkind='app'\nversion='{revision}'\ntemplate={template}\n[application]\nid='{name}'\n{section}\n[[installer_options]]\nid='linux'\nname='Main'\nplatform='linux'\nplatform_name='Linux'\narch='x86_64'\npath_dirs=['bin']\n[installer_options.installation]\ntype='tar_gz'\nsource='{ORIGIN}tool-{version}.tgz'\nsha256='{digest}'\n")).unwrap();
    git(&work, &["init", "-q", "-b", "main"]);
    git(&work, &["add", "vibe.toml"]);
    git(&work, &["commit", "-qm", "package"]);
    git(&work, &["tag", &format!("v{revision}")]);
    let remote = format!("org/org.example.{name}.git");
    git(root, &["clone", "--bare", name, &remote]);
    git(&root.join(&remote), &["update-server-info"]);
    add::add(add::Args {
        data_dir: root.join("index"),
        manifest,
        repo_url: Some(format!("{base}/{remote}")),
        r#ref: None,
        commit: Some(git(&work, &["rev-parse", "HEAD"])),
    })
    .unwrap();
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-075#TEMPLATE-DOCUMENT-READING"
)]
fn install_from_generated_index_checks_the_selected_versions_digest() {
    let fixture = AppRegistry::new();
    let root = fixture.root.path();
    let server = DirectoryServer::new(root.to_owned());
    let index = root.join("index");
    let registry = format!("{}/org", server.url);
    init::run(init::Args {
        data_dir: index.clone(),
        registry: "fixture".into(),
        registry_url: registry.clone(),
        naming: "fqdn".into(),
        force: false,
    })
    .unwrap();
    let one = payload(root, "1.0.0");
    let two = payload(root, "2.0.0");
    assert_ne!(one, two);
    let uncached = "a".repeat(64);
    assert_ne!(uncached, one);
    assert_ne!(uncached, two);
    fs::copy(
        root.join("dist/tool-2.0.0.tgz"),
        root.join("dist/tool-5.0.0.tgz"),
    )
    .unwrap();
    fs::write(root.join("dist/sums"), format!("{one}  tool-1.0.0.tgz\n")).unwrap();
    let mut versions = String::from("[template.versions]\nkind='list'\n");
    for (version, meta) in [
        ("1.0.0", format!("'{one}'")),
        ("2.0.0", format!("'{two}'")),
        ("3.0.0", String::new()),
        ("4.0.0", format!("'{}'", "z".repeat(64))),
        ("4.1.0", "12345".into()),
        ("4.2.0", "'abcd'".into()),
        ("4.3.0", "false".into()),
        ("5.0.0", format!("'{uncached}'")),
    ] {
        versions.push_str(&format!(
            "[[template.versions.item]]\nversion='{version}'\n"
        ));
        if !meta.is_empty() {
            versions.push_str(&format!("meta={{sha_linux_x86_64={meta}}}\n"));
        }
    }
    publish(
        root,
        &server.url,
        "tool",
        &versions,
        "{meta.sha_linux_x86_64}",
    );
    publish(root, &server.url, "literal", "", &one);
    publish(
        root,
        &server.url,
        "sums",
        &format!(
            "[template.versions]\nkind='list'\n[[template.versions.item]]\nversion='1.0.0'\n[template.digests]\nkind='sha256sums'\nurl='{ORIGIN}sums'\n"
        ),
        "{sha256:tool-{version}.tgz}",
    );
    verify::run(verify::Args {
        data_dir: index.clone(),
        json: false,
    })
    .unwrap();
    vibe_index::rebuild::run_check(&index).unwrap();
    let index_server = DirectoryServer::new(index);
    fs::write(
        fixture.settings().join("registry.toml"),
        format!(
            "[[registry]]\nname='fixture'\nurl='{registry}'\nindex_url='{}'\n",
            index_server.url
        ),
    )
    .unwrap();
    let remap = root.join("remap.toml");
    fs::write(
        &remap,
        format!("[[remap]]\nprefix='{ORIGIN}'\nurl='{}/dist/'\n", server.url),
    )
    .unwrap();
    let install = |key: &str| {
        let exact = key.replace('@', "@=");
        fixture
            .user
            .vibe()
            .current_dir(root)
            .env("HOME", fixture.home())
            .env("GIT_CONFIG_COUNT", "1")
            .env(
                "GIT_CONFIG_KEY_0",
                format!("url.file://{}/org/.insteadOf", root.display()),
            )
            .env("GIT_CONFIG_VALUE_0", format!("{registry}/"))
            .args([
                "install",
                "-g",
                &exact,
                "--assume-yes",
                "--remap",
                remap.to_str().unwrap(),
            ])
            .output()
            .unwrap()
    };
    for (name, version) in [
        ("tool", "1.0.0"),
        ("tool", "2.0.0"),
        ("literal", "1.0.0"),
        ("sums", "1.0.0"),
    ] {
        let key = format!("org.example/{name}@{version}");
        ok(&install(&key));
        let row = fixture.listed(&key);
        assert_eq!(row["status"], "ready", "{row}");
        let app_root = row["app_root"].as_str().unwrap();
        assert_eq!(
            fs::read_to_string(Path::new(app_root).join("bin/marker")).unwrap(),
            version
        );
    }
    assert!(index_server.count() > 0);
    for version in ["3.0.0", "4.0.0", "4.1.0", "4.2.0", "4.3.0", "5.0.0"] {
        let key = format!("org.example/tool@{version}");
        let reason = failed(&install(&key));
        assert!(fixture.listed(&key).is_null(), "{key}");
        if version == "5.0.0" {
            let rejected = format!(
                "`{}/dist/tool-5.0.0.tgz` does not match its declared sha256",
                server.url
            );
            assert!(reason.contains(&rejected), "{reason}");
        } else {
            let diagnostic = match version {
                "3.0.0" => "sha_linux_x86_64",
                "4.1.0" | "4.3.0" => "expected a string",
                _ => "must be a 64-digit hexadecimal digest",
            };
            assert!(reason.contains(diagnostic), "{reason}");
            assert!(
                !fixture
                    .settings()
                    .join(format!(
                        "cache/templates/org.example/tool/rendered/v{version}"
                    ))
                    .exists()
            );
        }
    }
}
