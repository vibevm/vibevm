//! The canonical form of vibe-change.toml (PROP-082 PIN-COMMAND-FOR-OPENSPEC).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#PIN-COMMAND-FOR-OPENSPEC");

use super::*;

const PINS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../formats/corpora/change-pins/e1/valid/representative.toml"
));

fn digest(c: char) -> String {
    format!("sha256:{}", c.to_string().repeat(64))
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#PIN-COMMAND-FOR-OPENSPEC"
)]
fn the_canonical_form_sorts_pins_and_escapes_strings() {
    let parsed = ChangePins::parse_str(PINS).unwrap();
    assert_eq!(parsed.render(), PINS);
    let mut shuffled = parsed.clone();
    shuffled.pins.reverse();
    shuffled.pins.push(Pin {
        capability: "a".into(),
        class: OperationClass::Remove,
        key: "Gone".into(),
        base: BasePin::Unpinned,
    });
    assert_eq!(shuffled.render(), PINS);
    let pins = ChangePins {
        recipe: "openspec/2.2#1".into(),
        pins: vec![
            Pin {
                capability: "session".into(),
                class: OperationClass::Replace,
                key: "Idle timeout".into(),
                base: BasePin::Digest(digest('b')),
            },
            Pin {
                capability: "session".into(),
                class: OperationClass::Remove,
                key: "Say \"hi\" \\ bye".into(),
                base: BasePin::Digest(digest('c')),
            },
            Pin {
                capability: "session".into(),
                class: OperationClass::Add,
                key: "Remember me".into(),
                base: BasePin::Absent,
            },
        ],
    };
    let text = pins.render();
    assert_eq!(
        text,
        format!(
            "schema = 1\nrecipe = \"openspec/2.2#1\"\n\n[[pin]]\ncapability = \"session\"\nclass = \"add\"\nkey = \"Remember me\"\nbase = \"absent\"\n\n[[pin]]\ncapability = \"session\"\nclass = \"remove\"\nkey = \"Say \\\"hi\\\" \\\\ bye\"\nbase = \"{}\"\n\n[[pin]]\ncapability = \"session\"\nclass = \"replace\"\nkey = \"Idle timeout\"\nbase = \"{}\"\n",
            digest('c'),
            digest('b')
        )
    );
    let back = ChangePins::parse_str(&text).unwrap();
    assert_eq!(back.pins.len(), 3);
    assert_eq!(back.pins[1].key, "Say \"hi\" \\ bye");
    assert_eq!(back.render(), text);
}
