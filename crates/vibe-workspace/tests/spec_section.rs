#![cfg(test)]

specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-035#URI-OBSERVED-SOURCE-READ"
);

use std::{fs, path::Path};
use tempfile::{TempDir, tempdir};
use vibe_core::{
    ContentHash, Group,
    manifest::{CURRENT_SCHEMA_VERSION, SpecFormat},
};
use vibe_workspace::{
    spec_section::{Disposition, ReadOptions, RefusalKind, read},
    vibedeps,
};

fn workspace() -> TempDir {
    let ws = tempdir().unwrap();
    fs::write(
        ws.path().join("vibe.toml"),
        "[project]\nname = \"host\"\ngroup = \"org.demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let common = ws.path().join("vibevm/vibespecs/common");
    fs::create_dir_all(&common).unwrap();
    fs::write(common.join("OWN.md"), "# Own {#root}\n\n## Commits {#commits}\n\nCOMMIT_RULES\n\n## Outer {#outer}\n\nOUTER_ONLY\n\n#embed spec://org.demo/host/common/OWN#commits\n").unwrap();
    ws
}

fn install_dep(ws: &Path) {
    let src = tempdir().unwrap();
    fs::write(
        src.path().join("vibe.toml"),
        "[package]\nname = \"dep\"\ngroup = \"org.demo\"\nversion = \"1.0.0\"\nkind = \"flow\"\n",
    )
    .unwrap();
    let common = src.path().join("vibevm/vibespecs/common");
    fs::create_dir_all(&common).unwrap();
    fs::write(
        common.join("GUIDE.md"),
        "# Guide {#root}\n\n## Rules {#rules}\n\nRULE_TEXT\n",
    )
    .unwrap();
    vibedeps::materialise_with_spec_format(
        ws,
        &Group::parse("org.demo").unwrap(),
        "dep",
        &semver::Version::parse("1.0.0").unwrap(),
        src.path(),
        vibedeps::CopyMode::Copy,
        SpecFormat::Xml,
        &ContentHash::parse(&format!("sha256:{}", "1".repeat(64))).unwrap(),
    )
    .unwrap();
    fs::write(ws.join("vibe.lock"), format!("[meta]\ngenerated_by = \"vibe-test\"\ngenerated_at = \"2026-11-22T00:00:00Z\"\nschema_version = {CURRENT_SCHEMA_VERSION}\n\n[[package]]\nkind = \"flow\"\ngroup = \"org.demo\"\nname = \"dep\"\nversion = \"1.0.0\"\nsource_url = \"https://example.invalid/org.demo.dep.git\"\ncontent_hash = \"sha256:deadbeef\"\nfiles_written = []\n")).unwrap();
}

#[test]
fn own_project_section_reads_with_authored_origin() {
    let ws = workspace();
    let address = "spec://org.demo/host/common/OWN#commits";
    let section = read(ws.path(), address, ReadOptions::default()).unwrap();
    assert!(section.ok);
    assert_eq!(section.command, "show section");
    assert_eq!(section.address, address);
    assert_eq!(section.package, "org.demo/host");
    assert_eq!(section.version.as_deref(), Some("0.1.0"));
    assert_eq!(section.file, "vibevm/vibespecs/common/OWN.md");
    assert_eq!(section.format, "markdown");
    assert_eq!(section.disposition, Disposition::Authored);
    assert!(section.text.contains("COMMIT_RULES"));
    assert!(!section.text.contains("OUTER_ONLY"));
    assert_eq!(
        section.sha256,
        vibedeps::sha256_bytes(section.text.as_bytes())
    );
}

#[test]
fn address_without_anchor_returns_whole_document() {
    let ws = workspace();
    let section = read(
        ws.path(),
        "spec://org.demo/host/common/OWN",
        ReadOptions::default(),
    )
    .unwrap();
    assert!(section.text.contains("COMMIT_RULES"));
    assert!(section.text.contains("OUTER_ONLY"));
}

#[test]
fn converted_dependency_section_reports_converted_origin() {
    let ws = workspace();
    install_dep(ws.path());
    let section = read(
        ws.path(),
        "spec://org.demo/dep/common/GUIDE#rules",
        ReadOptions::default(),
    )
    .unwrap();
    assert_eq!(section.package, "org.demo/dep");
    assert_eq!(section.version.as_deref(), Some("1.0.0"));
    assert_eq!(section.file, "vibevm/vibespecs/common/GUIDE.xml");
    assert_eq!(section.format, "xml");
    assert_eq!(section.disposition, Disposition::Converted);
    assert!(section.text.contains("RULE_TEXT"));
}

#[test]
fn unknown_package_refuses_not_installed() {
    let ws = workspace();
    let error = read(ws.path(), "spec://no.such/pkg/X#a", ReadOptions::default()).unwrap_err();
    assert_eq!(error.kind, RefusalKind::NotInstalled);
    assert_eq!(error.kind.as_str(), "not-installed");
}

#[test]
fn version_pin_mismatch_refuses() {
    let ws = workspace();
    install_dep(ws.path());
    let error = read(
        ws.path(),
        "spec://org.demo/dep@2.0.0/common/GUIDE#rules",
        ReadOptions::default(),
    )
    .unwrap_err();
    assert_eq!(error.kind, RefusalKind::VersionMismatch);
    assert!(error.message.contains("1.0.0"));
}

#[test]
fn missing_anchor_refuses() {
    let ws = workspace();
    let error = read(
        ws.path(),
        "spec://org.demo/host/common/OWN#nosuch",
        ReadOptions::default(),
    )
    .unwrap_err();
    assert_eq!(error.kind, RefusalKind::AnchorNotFound);
}

#[test]
fn missing_document_refuses() {
    let ws = workspace();
    let error = read(
        ws.path(),
        "spec://org.demo/host/common/NOPE",
        ReadOptions::default(),
    )
    .unwrap_err();
    assert_eq!(error.kind, RefusalKind::DocNotFound);
}

#[test]
fn invalid_address_refuses() {
    let ws = workspace();
    let error = read(ws.path(), "not-a-spec-address", ReadOptions::default()).unwrap_err();
    assert_eq!(error.kind, RefusalKind::InvalidAddress);
}

#[test]
fn embeds_expand_only_when_asked() {
    let ws = workspace();
    let address = "spec://org.demo/host/common/OWN#outer";
    let raw = read(ws.path(), address, ReadOptions::default()).unwrap();
    assert!(raw.text.contains("#embed spec://"));
    let expanded = read(
        ws.path(),
        address,
        ReadOptions {
            expand_embeds: true,
        },
    )
    .unwrap();
    assert!(expanded.text.contains("COMMIT_RULES"));
    assert!(!expanded.text.contains("#embed"));
    assert_eq!(
        expanded.sha256,
        vibedeps::sha256_bytes(expanded.text.as_bytes())
    );
}
