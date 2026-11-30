//! Same-version global application refresh through the public CLI.

#![cfg(target_os = "linux")]

mod common;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Output;

use common::app_registry::AppRegistry;
use serde_json::Value;
use sha2::{Digest, Sha256};

const PACKAGE: &str = "org.example/refresh-app";
const KEY: &str = "org.example/refresh-app@1.0.0";

fn publish(fixture: &AppRegistry, marker: &str) {
    publish_version(fixture, "1.0.0", marker);
}
fn publish_version(fixture: &AppRegistry, version: &str, marker: &str) {
    let package = fixture
        .registry()
        .join("org.example/refresh-app")
        .join(format!("v{version}"));
    fs::create_dir_all(&package).unwrap();
    let archive = package.join("tool.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
    let options = zip::write::SimpleFileOptions::default().unix_permissions(0o755);
    zip.start_file("bin/tool", options).unwrap();
    write!(zip, "#!/bin/sh\necho {marker}\n").unwrap();
    zip.finish().unwrap();
    let sha = format!("{:x}", Sha256::digest(fs::read(&archive).unwrap()));
    fixture.package(
        "refresh-app",
        version,
        "tool",
        &format!(
            "[installer_options.installation]\ntype = \"zip\"\nsource = \"tool.zip\"\nsha256 = \"{sha}\"\n\n\
             [[installer_options.launchers]]\nid = \"main\"\nname = \"Tool\"\nexecutable = \"$app_bin/tool\"\nkind = \"command\"\ndefault = true\n"
        ),
    );
}

fn success(output: Output) -> String {
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.status.success(), "status={} {text}", output.status);
    text
}

fn hashes(settings: &Path) -> Value {
    serde_json::from_slice(&fs::read(settings.join("applications/content-hashes.json")).unwrap())
        .unwrap()
}

fn hash(settings: &Path) -> String {
    let sidecar = hashes(settings);
    assert_eq!(sidecar["protocol"], "vibe-user-application-hashes/1");
    sidecar["installations"][KEY].as_str().unwrap().to_owned()
}

fn short(hash: &str) -> &str {
    let hex = hash.strip_prefix("sha256:").unwrap();
    &hex[..12]
}

fn installed_tool(fixture: &AppRegistry) -> PathBuf {
    fixture
        .settings()
        .join("opt/apps/tool/org.example.refresh-app@1.0.0/bin/tool")
}

fn outdated(fixture: &AppRegistry) -> String {
    success(fixture.vibe(&[
        "app",
        "outdated",
        "--registry",
        fixture.registry().to_str().unwrap(),
    ]))
}

fn exercise_refresh(verb: &[&str], package: Option<&str>) {
    let fixture = AppRegistry::new();
    publish(&fixture, "OLD_PAYLOAD");
    success(fixture.app(&["install", "-g"], PACKAGE, &[]));
    let old = hash(fixture.settings());
    let tool = installed_tool(&fixture);
    let old_bytes = fs::read(&tool).unwrap();
    assert!(String::from_utf8_lossy(&old_bytes).contains("OLD_PAYLOAD"));
    let index_before = fixture.index();
    // This simple fixture needs only v5; recording a hash must not raise its wire version.
    assert_eq!(index_before["protocol"], "vibe-user-applications/5");
    assert!(
        index_before["installations"][KEY]
            .get("contentHash")
            .is_none()
    );

    publish(&fixture, "NEW_PAYLOAD");
    let warning = outdated(&fixture);
    assert!(warning.contains("--refresh"), "{warning}");
    assert!(warning.contains(short(&old)), "{warning}");

    let registry = fixture.registry();
    let mut args = verb.to_vec();
    if let Some(package) = package {
        args.push(package);
    }
    args.extend_from_slice(&["--registry", registry.to_str().unwrap()]);
    let warning = success(fixture.vibe(&args));
    assert!(warning.contains("--refresh"), "{warning}");
    assert!(warning.contains(short(&old)), "{warning}");
    assert_eq!(fs::read(&tool).unwrap(), old_bytes);
    assert_eq!(hash(fixture.settings()), old);
    assert_eq!(fixture.index(), index_before);

    args.push("--refresh");
    if package.is_none() {
        let refusal = fixture.vibe(&args);
        assert!(!refusal.status.success());
        assert!(String::from_utf8_lossy(&refusal.stderr).contains("--assume-yes"));
        assert_eq!(fs::read(&tool).unwrap(), old_bytes);
        assert_eq!(fixture.index(), index_before);
        assert_eq!(hash(fixture.settings()), old);
        args.push("--assume-yes");
    }
    let review = success(fixture.vibe(&args));
    if package.is_none() {
        for cell in [
            "Installed",
            "Target",
            "Action",
            "Source",
            "refresh",
            short(&old),
        ] {
            assert!(review.contains(cell), "{review}");
        }
    }
    let new_bytes = fs::read(&tool).unwrap();
    assert!(String::from_utf8_lossy(&new_bytes).contains("NEW_PAYLOAD"));
    let new = hash(fixture.settings());
    assert_ne!(old, new);
    assert!(warning.contains(short(&new)), "{warning}");
    let after = outdated(&fixture);
    assert!(!after.contains("--refresh"), "{after}");
}

#[test]
fn install_refreshes_republished_global_application() {
    exercise_refresh(&["install", "-g"], Some("org.example/refresh-app@=1.0.0"));
}

#[test]
fn update_refreshes_republished_global_application() {
    exercise_refresh(&["update", "-g"], Some(PACKAGE));
}

#[test]
fn update_all_refreshes_republished_global_application() {
    exercise_refresh(&["update", "-g"], None);
}

#[test]
fn bare_global_update_reviews_version_upgrade_and_skips_empty_plan() {
    let fixture = AppRegistry::new();
    publish(&fixture, "v1");
    success(fixture.app(&["install", "-g"], PACKAGE, &[]));
    publish_version(&fixture, "1.1.0", "v2");
    let registry = fixture.registry();
    let registry = registry.to_str().unwrap();
    let review = success(fixture.vibe(&["update", "-g", "--assume-yes", "--registry", registry]));
    for cell in ["1.0.0", "1.1.0", "upgrade", "Action", "Source"] {
        assert!(review.contains(cell), "{review}");
    }
    let current = success(fixture.vibe(&["update", "-g", "--registry", registry]));
    assert!(
        current.contains("All applications are up to date"),
        "{current}"
    );
    let bad = fixture.vibe(&["update", "-g", "--all", PACKAGE]);
    assert!(!bad.status.success());
}
