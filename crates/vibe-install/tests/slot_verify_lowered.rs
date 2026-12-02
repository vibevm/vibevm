//! The verify strategy does not trust a slot whose lowered tree is not current
//! (PROP-081 #SLOT-CURRENCY).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#SLOT-CURRENCY");

use std::fs;
use std::path::Path;

use vibe_core::manifest::{Manifest, SpecFormat};
use vibe_core::{ContentHash, PackageKind};
use vibe_workspace::install::ResolvedDep;
use vibe_workspace::vibedeps::{
    CopyMode, materialise_with_spec_format, read_slot_record, sha256_bytes, slot_abs_path,
    write_slot_record,
};

const SPEC: &str = "# Session\n\n## Purpose\n\nSessions keep a signed-in user recognised between requests for a limited time.\n\n## Requirements\n\n### Requirement: Idle timeout\n\nThe system SHALL end a session after 15 minutes without activity.\n\n#### Scenario: Active session is kept\n\n- **WHEN** a request arrives within 15 minutes\n- **THEN** the session stays open\n";

const MANIFEST: &str = "[package]\nname = 'session-policy'\ngroup = 'org.acme'\nkind = 'flow'\nversion = '1.0.0'\n\n[[package.sources]]\ndirectory = 'openspec'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '2.2'\nmount = 'openspec'\n";

fn write(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

#[test]
fn a_slot_whose_lowered_tree_is_from_another_recipe_is_not_verified() {
    let workspace = tempfile::tempdir().unwrap();
    let source = tempfile::tempdir().unwrap();
    write(source.path(), "vibe.toml", MANIFEST);
    write(source.path(), "openspec/specs/session/spec.md", SPEC);
    let manifest = Manifest::parse_str(MANIFEST).unwrap();
    let package = manifest.package.clone().unwrap();
    let hash = ContentHash::parse(
        "sha256:2222222222222222222222222222222222222222222222222222222222222222",
    )
    .unwrap();
    materialise_with_spec_format(
        workspace.path(),
        &package.group,
        &package.name,
        &package.version,
        source.path(),
        CopyMode::Copy,
        SpecFormat::Mixed,
        &hash,
    )
    .unwrap();
    let dep = ResolvedDep {
        kind: PackageKind::Flow,
        group: package.group.clone(),
        name: package.name.clone(),
        version: package.version.clone(),
        content_dir: source.path().to_path_buf(),
        source_hash: Some(hash),
        embedded_sources: Vec::new(),
        manifest,
        requires: Vec::new(),
        admitted_by: None,
        via_override: None,
        source_mutable: false,
        in_place_changed: None,
        configuration: None,
    };
    let rows = std::slice::from_ref(&dep);
    assert!(vibe_install::resolution_slots_verified(
        workspace.path(),
        rows,
        SpecFormat::Mixed
    ));
    let slot = slot_abs_path(
        workspace.path(),
        &package.group,
        &package.name,
        &package.version,
    );
    let tree = slot.join("vibevm/vibespecs/openspec/LOWERED.toml");
    let stale = fs::read_to_string(&tree)
        .unwrap()
        .replace("openspec/2.2#1", "openspec/2.2#99");
    fs::write(&tree, &stale).unwrap();
    let mut record = read_slot_record(&slot).unwrap();
    for row in &mut record.files {
        if row.path == "vibevm/vibespecs/openspec/LOWERED.toml" {
            row.sha256 = sha256_bytes(stale.as_bytes());
        }
    }
    write_slot_record(&slot, &record).unwrap();
    assert!(!vibe_install::resolution_slots_verified(
        workspace.path(),
        rows,
        SpecFormat::Mixed
    ));
}
