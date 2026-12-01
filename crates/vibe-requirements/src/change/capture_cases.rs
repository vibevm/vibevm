use super::*;
use std::fs;
use vibe_core::layout::{current_specs_root, current_vibedeps_root};
use vibe_core::manifest::SpecFormat;
use vibe_spec::SelfCoordinate;
use vibe_workspace::vibedeps::{
    SLOT_RECORD_SCHEMA, SlotFile, SlotRecord, sha256_bytes, write_slot_record,
};

const LOCK: &str = r#"[meta]
generated_by = "vibe 1.0.12"
generated_at = "2026-11-22T13:34:20Z"
schema_version = 7
root_dependencies = ["org.example/payments@=1.0.0"]

[[package]]
kind = "feat"
name = "payments"
group = "org.example"
version = "1.0.0"
source_url = "file:///fixture/payments"
content_hash = "sha256:c8301bd4a5915b8c2ef9982582eac2153ef28c84a64b4b887d7803b4c07c5ed8"
files_written = []
admitted_by = "root-edge"
source_kind = "registry"
"#;
const MANIFEST: &str =
    "[package]\ngroup='org.example'\nname='payments'\nkind='feat'\nversion='1.0.0'\n";
const SPEC: &str = "# Payments\n\n@fact:DELIVERY Payouts version 1.0.0. @status:spec/done\n";

fn world() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("vibe.lock"), LOCK).unwrap();
    let slot = root
        .path()
        .join(current_vibedeps_root())
        .join("org.example.payments")
        .join("1.0.0");
    let document = current_specs_root().join("FEAT-004.md");
    fs::create_dir_all(slot.join(current_specs_root())).unwrap();
    fs::write(slot.join("vibe.toml"), MANIFEST).unwrap();
    fs::write(slot.join(&document), SPEC).unwrap();
    write_slot_record(
        &slot,
        &SlotRecord {
            schema: SLOT_RECORD_SCHEMA,
            source_hash: vibe_core::ContentHash::parse(&format!("sha256:{}", "0".repeat(64)))
                .unwrap(),
            spec_format: SpecFormat::Mixed,
            converter_recipe: None,
            derived_hash: None,
            overlay_hash: None,
            files: vec![
                SlotFile {
                    path: "vibe.toml".into(),
                    sha256: sha256_bytes(MANIFEST.as_bytes()),
                    source: None,
                    disposition: None,
                },
                SlotFile {
                    path: vibe_core::machine_json_path(&document),
                    sha256: sha256_bytes(SPEC.as_bytes()),
                    source: None,
                    disposition: None,
                },
            ],
        },
    )
    .unwrap();
    root
}

fn consumer() -> SelfCoordinate {
    SelfCoordinate::new(Some("org.consumer".into()), "demo".into())
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-AUTHORED-GRAMMAR"
)]
fn capture_reads_locked_pin_and_slot_hashes() {
    let w = world();
    // Change the current bytes without updating the record: capture reports the installed digests.
    let slot = w
        .path()
        .join(current_vibedeps_root())
        .join("org.example.payments/1.0.0");
    fs::write(
        slot.join(current_specs_root()).join("FEAT-004.md"),
        "edited after installation",
    )
    .unwrap();
    let c = capture_origin(
        w.path(),
        &consumer(),
        "spec://org.example/payments/FEAT-004#DELIVERY",
    )
    .unwrap();
    assert_eq!(c.package, "feat:org.example/payments@=1.0.0");
    assert_eq!(
        c.manifest_sha256,
        format!("sha256:{}", sha256_bytes(MANIFEST.as_bytes()))
    );
    assert_eq!(
        c.document_sha256,
        format!("sha256:{}", sha256_bytes(SPEC.as_bytes()))
    );
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-AUTHORED-GRAMMAR"
)]
fn capture_refuses_a_package_that_is_not_locked() {
    let w = world();
    assert!(
        matches!(capture_origin(w.path(), &consumer(), "spec://org.example/other/FEAT-004#DELIVERY"), Err(OriginCaptureError::NotInstalled { coordinate }) if coordinate == "org.example/other")
    );
}
