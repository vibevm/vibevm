specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#PINS-READ-REFUSALS");
use super::*;
use std::path::Path;

const PINS: &str = r#"schema = 1
recipe = "openspec/2.2#1"

[[pin]]
capability = "notifications"
class = "add"
key = "Daily digest"
base = "absent"

[[pin]]
capability = "session"
class = "replace"
key = "Idle timeout"
base = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
"#;

fn pin(body: &str) -> String {
    format!("schema = 1\nrecipe = \"openspec/2.2#1\"\n[[pin]]\n{body}")
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#PINS-READ-REFUSALS")]
fn pins_read_in_file_order() {
    let parsed = ChangePins::parse_str(PINS).unwrap();
    assert_eq!(parsed.recipe, "openspec/2.2#1");
    assert_eq!(
        parsed.pins,
        [
            Pin {
                capability: "notifications".into(),
                class: OperationClass::Add,
                key: "Daily digest".into(),
                base: BasePin::Absent
            },
            Pin {
                capability: "session".into(),
                class: OperationClass::Replace,
                key: "Idle timeout".into(),
                base: BasePin::Digest(format!("sha256:{}", "a".repeat(64)))
            },
        ]
    );
    assert!(
        ChangePins::parse_str("schema = 1\nrecipe = \"openspec/2.2#1\"\n")
            .unwrap()
            .pins
            .is_empty()
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#PINS-READ-REFUSALS")]
fn pins_refuse_each_kind_naming_pin_and_key() {
    use PinsErrorKind::*;
    let r = |t: &str| ChangePins::parse_str(t).unwrap_err();
    for (input, kind, at, key) in [
        (
            "schema = 1\nrecipe = \n".to_string(),
            Syntax,
            "document",
            "document",
        ),
        (
            "schema = 2\nrecipe = \"x\"\n".to_string(),
            UnknownEpoch,
            "document",
            "schema",
        ),
        ("schema = 1\n".to_string(), Field, "document", "recipe"),
        (
            "schema = 1\nrecipe = \"x\"\nextra = 1\n".to_string(),
            Field,
            "document",
            "extra",
        ),
        (
            "schema = \"1\"\nrecipe = \"x\"\n".to_string(),
            Syntax,
            "document",
            "schema",
        ),
        (
            "schema = 1\nrecipe = \"x\"\npin = 3\n".to_string(),
            Syntax,
            "document",
            "pin",
        ),
        (
            pin(
                "capability = \"s\"\nclass = \"add\"\nkey = \"K\"\nbase = \"absent\"\nowner = \"x\"\n",
            ),
            Field,
            "pin #1",
            "owner",
        ),
        (
            pin("capability = \"s\"\nclass = \"add\"\nkey = \"K\"\n"),
            Field,
            "pin #1",
            "base",
        ),
        (
            pin("capability = \"s\"\nclass = \"add\"\nkey = 1\nbase = \"absent\"\n"),
            Syntax,
            "pin #1",
            "key",
        ),
        (
            pin("capability = \"s\"\nclass = \"retext\"\nkey = \"K\"\nbase = \"absent\"\n"),
            Class,
            "pin #1",
            "class",
        ),
        (
            pin("capability = \"\"\nclass = \"add\"\nkey = \"K\"\nbase = \"absent\"\n"),
            Field,
            "pin #1",
            "capability",
        ),
        (
            pin("capability = \"s\"\nclass = \"replace\"\nkey = \"K\"\nbase = \"absent\"\n"),
            Base,
            "pin #1",
            "base",
        ),
        (
            pin("capability = \"s\"\nclass = \"add\"\nkey = \"K\"\nbase = \"sha256:00\"\n"),
            Base,
            "pin #1",
            "base",
        ),
        (
            format!(
                "{}[[pin]]\ncapability = \"s\"\nclass = \"add\"\nkey = \"K\"\nbase = \"absent\"\n",
                pin("capability = \"s\"\nclass = \"add\"\nkey = \"K\"\nbase = \"absent\"\n")
            ),
            Duplicate,
            "pin #2",
            "key",
        ),
        (pin("base = 1\nkey = true\n"), Field, "pin #1", "capability"),
        (
            "schema=1\nrecipe=\"x\"\npin=[{},2]\n".into(),
            Syntax,
            "pin #2",
            "pin",
        ),
        ("schema=1\nz=1\na=2\n".into(), Field, "document", "a"),
    ] {
        let e = r(&input);
        assert_eq!(
            (e.kind, e.at.as_str(), e.key.as_str()),
            (kind, at, key),
            "{input}"
        );
        if kind == Class {
            assert!(e.to_string().starts_with("violates REQ spec://org.vibevm.core/vibevm/common/PROP-082#PINS-READ-REFUSALS: class refusal at pin #1 key class"));
        }
    }
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#PINS-FILE-FORMAT-REGISTRATION"
)]
fn registered_pins_corpus_uses_the_actual_reader() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let registry: toml::Value =
        toml::from_str(&std::fs::read_to_string(root.join("formats/REGISTRY.toml")).unwrap())
            .unwrap();
    let entry = &registry["format"]["change-pins"];
    assert_eq!(entry["epoch"].as_integer(), Some(1));
    assert_eq!(entry["schema"].as_str(), Some("none"));
    assert_eq!(entry["recoverable"].as_bool(), Some(false));
    assert_eq!(entry["foreign_parsers"].as_str(), Some("ours"));
    assert_eq!(entry["unknown_fields"].as_str(), Some("deny"));
    assert_eq!(entry["sunset"].as_str(), Some("none"));
    let corpus = root.join(entry["corpus"].as_str().unwrap());
    let valid = std::fs::read_to_string(corpus.join("valid/representative.toml")).unwrap();
    assert_eq!(valid, PINS);
    assert_eq!(ChangePins::parse_str(&valid).unwrap().pins.len(), 2);
    for (file, kind) in [
        ("semantic-gap/duplicate-pin.toml", PinsErrorKind::Duplicate),
        ("semantic-gap/add-with-digest.toml", PinsErrorKind::Base),
        ("structural-invalid/unknown-key.toml", PinsErrorKind::Field),
    ] {
        let text = std::fs::read_to_string(corpus.join(file)).unwrap();
        assert_eq!(
            ChangePins::parse_str(&text).unwrap_err().kind,
            kind,
            "{file}"
        );
    }
}
