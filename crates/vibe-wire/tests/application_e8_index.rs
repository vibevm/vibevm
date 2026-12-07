//! `vibe-user-applications/9` (`schemas/application/e8/index.jtd.json`)
//! round-trips its corpus, preserves per-launcher `env` and `systemLauncher`
//! on both `Launcher` and `Installation`, omits empty/default optional fields,
//! rejects unknown fields strictly, and is refused by frozen `e7` readers.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::{Value, json};
use vibe_wire::generated::application::e7::index::ApplicationIndex as E7ApplicationIndex;
use vibe_wire::generated::application::e8::index::{ApplicationIndex, Installation, Launcher};
use vibe_wire::generated::format_id::{FormatId, UnknownFields};

fn e8_corpus() -> Vec<u8> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("formats/corpora/application/e8");
    std::fs::read(root.join("index.json")).unwrap()
}

#[test]
fn e8_index_roundtrips_and_denies_unknown_fields() {
    let bytes = e8_corpus();
    let authored: Value = serde_json::from_slice(&bytes).unwrap();
    let decoded: ApplicationIndex = serde_json::from_slice(&bytes).unwrap();

    assert_eq!(decoded.protocol, "vibe-user-applications/9");
    let installation: &Installation = decoded
        .installations
        .get("org.example/corpus@1.0.0")
        .expect("corpus installation must be present");
    assert!(installation.system_launcher);

    let launcher: &Launcher = installation
        .launchers
        .first()
        .expect("corpus launcher must be present");
    assert!(launcher.system_launcher);
    assert_eq!(
        launcher.env,
        BTreeMap::from([
            ("CORPUS_MODE".to_string(), "strict".to_string()),
            ("RUST_LOG".to_string(), "info".to_string()),
        ])
    );

    // Exact round-trip against the golden corpus.
    assert_eq!(serde_json::to_value(&decoded).unwrap(), authored);

    // Omitting optional e8 fields decodes to defaults and re-serializes without them.
    let mut minimal_launcher_json = serde_json::to_value(launcher).unwrap();
    let launcher_obj = minimal_launcher_json.as_object_mut().unwrap();
    launcher_obj.remove("env");
    launcher_obj.remove("systemLauncher");
    let minimal_launcher: Launcher = serde_json::from_value(minimal_launcher_json).unwrap();
    assert!(minimal_launcher.env.is_empty());
    assert!(!minimal_launcher.system_launcher);
    let reserialized_launcher = serde_json::to_value(&minimal_launcher).unwrap();
    assert!(reserialized_launcher.get("env").is_none());
    assert!(reserialized_launcher.get("systemLauncher").is_none());

    let mut minimal_inst_json = serde_json::to_value(installation).unwrap();
    minimal_inst_json
        .as_object_mut()
        .unwrap()
        .remove("systemLauncher");
    let minimal_inst: Installation = serde_json::from_value(minimal_inst_json).unwrap();
    assert!(!minimal_inst.system_launcher);
    assert!(
        serde_json::to_value(&minimal_inst)
            .unwrap()
            .get("systemLauncher")
            .is_none()
    );

    // Unknown field on root ApplicationIndex is denied.
    let mut bad_root = authored.clone();
    bad_root
        .as_object_mut()
        .unwrap()
        .insert("unexpectedRoot".into(), json!(true));
    assert!(serde_json::from_value::<ApplicationIndex>(bad_root).is_err());

    // Unknown field on Installation is denied.
    let mut bad_installation = serde_json::to_value(installation).unwrap();
    bad_installation
        .as_object_mut()
        .unwrap()
        .insert("unexpectedInstallation".into(), json!("nope"));
    assert!(serde_json::from_value::<Installation>(bad_installation).is_err());

    // Unknown field on Launcher is denied.
    let mut bad_launcher = serde_json::to_value(launcher).unwrap();
    bad_launcher
        .as_object_mut()
        .unwrap()
        .insert("unexpectedLauncher".into(), json!(123));
    assert!(serde_json::from_value::<Launcher>(bad_launcher).is_err());

    // Frozen e7 reader must reject the e8 corpus carrying env/systemLauncher.
    assert!(serde_json::from_slice::<E7ApplicationIndex>(&bytes).is_err());

    // Registry metadata matches epoch 8 + archived v8 (epoch 7) with strict denial.
    assert_eq!(FormatId::ApplicationIndex.epoch(), 8);
    assert_eq!(FormatId::ApplicationIndexV8.epoch(), 7);
    assert_eq!(
        FormatId::ApplicationIndex.unknown_fields(),
        UnknownFields::Deny
    );
    assert_eq!(
        FormatId::ApplicationIndexV8.unknown_fields(),
        UnknownFields::Deny
    );
    assert!(!FormatId::ApplicationIndex.recoverable());
    assert!(!FormatId::ApplicationIndexV8.recoverable());
}
