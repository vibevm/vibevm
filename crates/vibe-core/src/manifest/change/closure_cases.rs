//! Corpus and rendering checks for the native closure record.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD");
use super::*;

const VALID: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../formats/corpora/change-closure/e1/valid/representative.toml"
));

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD")]
fn closure_renders_the_prop_example_byte_for_byte() {
    let hash = |hex: &str| format!("sha256:{}", hex.repeat(64));
    let first = ClosureOperation {
        id: "op-1".into(),
        target: "spec://org.acme/auth/common/SESSION#IDLE-TIMEOUT".into(),
        base: Some(hash("a")),
        result: Some(hash("c")),
    };
    let third = ClosureOperation {
        id: "op-3".into(),
        target: "spec://org.acme/auth/common/SESSION#REMEMBER-ME".into(),
        base: Some("absent".into()),
        result: Some(hash("e")),
    };
    let record = ClosureRecord {
        change: "chg-0123456789abcdef0123456789abcdef".into(),
        delta_identity: hash("d"),
        operations: vec![third.clone(), first.clone()],
    };
    assert_eq!(record.render(), VALID);
    let parsed = ClosureRecord::parse_str(VALID).unwrap();
    assert_eq!(parsed.operations, [first, third]);
    assert_eq!(parsed.operations[1].base.as_deref(), Some("absent"));
    let (header, body) = VALID.split_once("\n[[operation]]").unwrap();
    let (op1, op3) = body.split_once("\n[[operation]]").unwrap();
    let reversed = format!("{header}\n[[operation]]{op3}\n[[operation]]{op1}");
    assert_eq!(ClosureRecord::parse_str(&reversed).unwrap(), record);
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-FORMAT-REGISTRATION"
)]
fn registered_closure_corpus_uses_the_actual_reader() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let registry: toml::Value =
        toml::from_str(&std::fs::read_to_string(root.join("formats/REGISTRY.toml")).unwrap())
            .unwrap();
    let entry = &registry["format"]["change-closure"];
    assert_eq!(entry["epoch"].as_integer(), Some(1));
    assert_eq!(entry["schema"].as_str(), Some("none"));
    assert_eq!(entry["recoverable"].as_bool(), Some(false));
    assert_eq!(entry["foreign_parsers"].as_str(), Some("ours"));
    assert_eq!(entry["unknown_fields"].as_str(), Some("deny"));
    assert_eq!(entry["sunset"].as_str(), Some("none"));
    let corpus = root.join(entry["corpus"].as_str().unwrap());
    let text = std::fs::read_to_string(corpus.join("valid/representative.toml")).unwrap();
    assert_eq!(ClosureRecord::parse_str(&text).unwrap().render(), VALID);
    for (file, key) in [
        ("semantic-gap/unknown-epoch.toml", "schema"),
        ("structural-invalid/unknown-key.toml", "document"),
    ] {
        let text = std::fs::read_to_string(corpus.join(file)).unwrap();
        assert_eq!(
            ClosureRecord::parse_str(&text).unwrap_err().key,
            key,
            "{file}"
        );
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD")]
fn optional_pins_are_omitted_but_supplied_pins_are_validated() {
    let mut record = ClosureRecord::parse_str(VALID).unwrap();
    record.operations.truncate(1);
    record.operations[0].base = None;
    record.operations[0].result = None;
    let text = record.render();
    assert!(!text.contains("base =") && !text.contains("result ="));
    assert_eq!(ClosureRecord::parse_str(&text).unwrap(), record);
    for (key, value, reason) in [
        ("base", "sha256:f", "pin has the wrong form"),
        ("result", "absent", "result must be a digest"),
        ("extra", "x", "not a closure document of the known shape"),
    ] {
        let error = ClosureRecord::parse_str(&format!("{text}{key} = \"{value}\"\n")).unwrap_err();
        assert_eq!(error.key, if key == "extra" { "document" } else { key });
        assert_eq!(error.reason, reason);
    }
    let error = ClosureRecord::parse_str(&text.replace(
        &record.delta_identity,
        &record.delta_identity.to_uppercase(),
    ))
    .unwrap_err();
    assert_eq!(error.key, "delta_identity");
}
