//! LOWERED.toml: the one layout, any layout read back, and every refusal.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST-READER");

use super::*;
use std::collections::BTreeMap;

fn hash(digit: char) -> String {
    format!("sha256:{}", digit.to_string().repeat(64))
}

fn unit(id: &str, start_line: u32, end_line: u32) -> UnitOrigin {
    UnitOrigin {
        id: id.to_string(),
        start_line,
        end_line,
        attrs: BTreeMap::new(),
    }
}

fn example() -> LoweredManifest {
    let mut story = unit("US1", 21, 34);
    story.attrs.insert("priority".to_string(), "P1".to_string());
    LoweredManifest {
        schema: 1,
        recipe: "openspec/2.2#1".to_string(),
        converter_recipe: "specdoc/4".to_string(),
        source_directory: "openspec".to_string(),
        documents: vec![
            ManifestDocument {
                path: "007-remember-me/spec".to_string(),
                space: Space::Change,
                change: Some("007-remember-me".to_string()),
                source: "specs/007-remember-me/spec.md".to_string(),
                source_sha256: hash('3'),
                output_sha256: hash('4'),
                units: vec![story],
            },
            ManifestDocument {
                path: "session".to_string(),
                space: Space::Baseline,
                change: None,
                source: "specs/session/spec.md".to_string(),
                source_sha256: hash('1'),
                output_sha256: hash('2'),
                units: vec![
                    unit("Purpose", 3, 5),
                    unit("Requirements", 7, 21),
                    unit("Idle_timeout", 9, 21),
                    unit("Idle_timeout-s-Active_session_is_kept", 13, 16),
                    unit("Idle_timeout-s-Session_ends_when_idle", 18, 21),
                ],
            },
        ],
    }
}

const EXPECTED: &str = r##"schema = 1
recipe = "openspec/2.2#1"
converter_recipe = "specdoc/4"
source_directory = "openspec"

[[document]]
path = "007-remember-me/spec"
space = "change"
change = "007-remember-me"
source = "specs/007-remember-me/spec.md"
source_sha256 = "sha256:3333333333333333333333333333333333333333333333333333333333333333"
output_sha256 = "sha256:4444444444444444444444444444444444444444444444444444444444444444"

[[document.unit]]
id = "US1"
start_line = 21
end_line = 34
attrs = { priority = "P1" }

[[document]]
path = "session"
space = "baseline"
source = "specs/session/spec.md"
source_sha256 = "sha256:1111111111111111111111111111111111111111111111111111111111111111"
output_sha256 = "sha256:2222222222222222222222222222222222222222222222222222222222222222"

[[document.unit]]
id = "Purpose"
start_line = 3
end_line = 5

[[document.unit]]
id = "Requirements"
start_line = 7
end_line = 21

[[document.unit]]
id = "Idle_timeout"
start_line = 9
end_line = 21

[[document.unit]]
id = "Idle_timeout-s-Active_session_is_kept"
start_line = 13
end_line = 16

[[document.unit]]
id = "Idle_timeout-s-Session_ends_when_idle"
start_line = 18
end_line = 21
"##;

fn base() -> String {
    format!(
        "schema = 1\nrecipe = \"openspec/2.2#1\"\nconverter_recipe = \"specdoc/4\"\nsource_directory = \"openspec\"\n\n[[document]]\npath = \"session\"\nspace = \"baseline\"\nsource = \"specs/session/spec.md\"\nsource_sha256 = \"{}\"\noutput_sha256 = \"{}\"\n\n[[document.unit]]\nid = \"Idle_timeout\"\nstart_line = 9\nend_line = 21\n",
        hash('1'),
        hash('2')
    )
}

fn invalid(key: &str, reason: &'static str) -> ManifestError {
    ManifestError::InvalidValue {
        key: key.to_string(),
        reason,
    }
}

#[test]
fn the_writer_emits_the_one_layout() {
    assert_eq!(example().to_toml(), EXPECTED);
}

#[test]
fn the_reader_takes_any_layout_and_round_trips() {
    assert_eq!(LoweredManifest::parse(EXPECTED), Ok(example()));
    let inline = format!(
        "recipe = \"openspec/2.2#1\"\nschema = 1\nsource_directory = \"openspec\"\nconverter_recipe = \"specdoc/4\"\ndocument = [ {{ space = \"baseline\", path = \"session\", source = \"specs/session/spec.md\", output_sha256 = \"{}\", source_sha256 = \"{}\", unit = [ {{ end_line = 21, id = \"Idle_timeout\", start_line = 9 }} ] }} ]\n",
        hash('2'),
        hash('1')
    );
    let parsed = LoweredManifest::parse(&inline).unwrap();
    assert_eq!(LoweredManifest::parse(&base()), Ok(parsed.clone()));
    assert_eq!(LoweredManifest::parse(&parsed.to_toml()), Ok(parsed));
    let empty = "schema = 1\nrecipe = \"speckit/1.4#1\"\nconverter_recipe = \"specdoc/4\"\nsource_directory = \".\"\n";
    let tree = LoweredManifest::parse(empty).unwrap();
    assert!(tree.documents.is_empty());
    assert_eq!(tree.to_toml(), empty);
}

#[test]
fn the_reader_refuses_every_broken_manifest() {
    let good = base();
    let second = |path: &str| {
        format!(
            "{good}\n[[document]]\npath = \"{path}\"\nspace = \"baseline\"\nsource = \"specs/x/spec.md\"\nsource_sha256 = \"{}\"\noutput_sha256 = \"{}\"\n",
            hash('1'),
            hash('2')
        )
    };
    let attrs =
        |table: &str| good.replace("end_line = 21", &format!("end_line = 21\nattrs = {table}"));
    let words =
        "must map names matching [a-z][a-z0-9-]* to non-empty text without control characters";
    let cases: Vec<(String, ManifestError)> = vec![
        (
            format!("extra = 1\n{good}"),
            ManifestError::UnknownKey("extra".into()),
        ),
        (
            good.replace("end_line = 21", "end_line = 21\nweight = 2"),
            ManifestError::UnknownKey("document.unit.weight".into()),
        ),
        (
            good.replace("recipe = \"openspec/2.2#1\"\n", ""),
            ManifestError::MissingKey("recipe".into()),
        ),
        (
            good.replace("schema = 1", "schema = \"1\""),
            invalid("schema", "must be the integer 1"),
        ),
        (
            good.replace("schema = 1", "schema = 2"),
            invalid("schema", "must be the integer 1"),
        ),
        (
            good.replace("openspec/2.2#1", "openspec/2.2"),
            invalid("recipe", "must be a recipe id such as `openspec/2.2#1`"),
        ),
        (
            good.replace("path = \"session\"", "path = 3"),
            invalid("document.path", "must be a string"),
        ),
        (
            good.replace("space = \"baseline\"", "space = \"open\""),
            invalid("document.space", "must be `baseline`, `change` or `closed`"),
        ),
        (
            good.replace(
                "space = \"baseline\"",
                "space = \"baseline\"\nchange = \"x\"",
            ),
            invalid(
                "document.change",
                "must be present exactly when `space` is `change` or `closed`",
            ),
        ),
        (
            good.replace("space = \"baseline\"", "space = \"change\""),
            invalid(
                "document.change",
                "must be present exactly when `space` is `change` or `closed`",
            ),
        ),
        (
            good.replace("sha256:1111", "sha256:AAAA"),
            invalid(
                "document.source_sha256",
                "must be `sha256:` and 64 lowercase hexadecimal digits",
            ),
        ),
        (
            good.replace("start_line = 9", "start_line = 0"),
            invalid(
                "document.unit.start_line",
                "must be an integer from 1 to 4294967295",
            ),
        ),
        (
            good.replace("end_line = 21", "end_line = 8"),
            invalid("document.unit.end_line", "must not be below `start_line`"),
        ),
        (
            second("alpha"),
            invalid(
                "document.path",
                "must be sorted in byte order and occur once",
            ),
        ),
        (
            second("session"),
            invalid(
                "document.path",
                "must be sorted in byte order and occur once",
            ),
        ),
        (
            attrs("{}"),
            invalid("document.unit.attrs", "must be a non-empty table"),
        ),
        (
            attrs("{ Priority = \"P1\" }"),
            invalid("document.unit.attrs", words),
        ),
        (
            attrs("{ priority = \"\" }"),
            invalid("document.unit.attrs", words),
        ),
    ];
    for (text, error) in cases {
        assert_eq!(LoweredManifest::parse(&text), Err(error), "{text}");
    }
    assert!(matches!(
        LoweredManifest::parse("schema = "),
        Err(ManifestError::Syntax(_))
    ));
    let message = ManifestError::MissingKey("recipe".into()).to_string();
    assert!(message.contains("`recipe`"), "{message}");
    assert!(
        message.contains("spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST"),
        "{message}"
    );
}
