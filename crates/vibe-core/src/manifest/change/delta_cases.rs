//! Reader cases for native overlay operations.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-DOCUMENT");
use super::*;
use std::path::Path;

const ID: &str = "chg-0123456789abcdef0123456789abcdef";
const TEXT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../formats/corpora/change-manifest/e1/valid/representative.toml"
));

pub(super) fn change() -> ChangeManifest {
    let c = ChangeContext::for_node(
        &Manifest::parse_str("[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n")
            .unwrap(),
        ".",
        Some(Path::new("docs/custom-specs")),
    )
    .unwrap();
    ChangeManifest::parse_str(TEXT, &c, &c.directory(&ChangeId::parse(ID).unwrap())).unwrap()
}

pub(super) const DELTA: &str = r#"# Authored overlay of the fixture change.
schema = 1

[[operation]]
id = "op-1"
class = "replace"
target = "spec://org.fixture/alpha/common/SESSION#IDLE-TIMEOUT"
base = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
payload = "payload/op-1.xml"

[[operation]]
id = "op-2"
class = "remove"
target = "spec://org.fixture/alpha/common/SESSION#LEGACY-GRACE"
base = "sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
reason = "Superseded by IDLE-TIMEOUT."
heir = "spec://org.fixture/alpha/common/SESSION#IDLE-TIMEOUT"

[[operation]]
id = "op-3"
class = "add"
target = "spec://org.fixture/alpha/common/SESSION#REMEMBER-ME"
parent = "spec://org.fixture/alpha/common/SESSION#REQUIREMENTS"
base = "absent"
payload = "payload/op-3.xml"

[[operation]]
id = "op-4"
class = "rename"
target = "spec://org.fixture/alpha/common/SESSION#LOGOUT"
to_key = "EXPLICIT-LOGOUT"
"#;

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-DOCUMENT")]
fn delta_reads_operations_in_file_order() {
    let change = change();
    let delta = ChangeDelta::parse_str(DELTA, &change).unwrap();
    let ops = delta.operations();
    assert_eq!(
        ops.iter().map(|op| op.id.as_str()).collect::<Vec<_>>(),
        ["op-1", "op-2", "op-3", "op-4"]
    );
    assert_eq!(ops[0].class, OperationClass::Replace);
    assert_eq!(
        ops[0].base,
        BasePin::Digest(format!("sha256:{}", "a".repeat(64)))
    );
    assert_eq!(ops[0].payload.as_deref(), Some("payload/op-1.xml"));
    assert_eq!(
        ops[1].reason.as_deref(),
        Some("Superseded by IDLE-TIMEOUT.")
    );
    assert_eq!(
        ops[1].heir.as_deref(),
        Some("spec://org.fixture/alpha/common/SESSION#IDLE-TIMEOUT")
    );
    assert_eq!(ops[2].class, OperationClass::Add);
    assert_eq!(ops[2].base, BasePin::Absent);
    assert_eq!(
        ops[2].parent.as_deref(),
        Some("spec://org.fixture/alpha/common/SESSION#REQUIREMENTS")
    );
    assert_eq!(ops[3].class, OperationClass::Rename);
    assert_eq!(ops[3].base, BasePin::Unpinned);
    assert_eq!(ops[3].to_key.as_deref(), Some("EXPLICIT-LOGOUT"));
    assert!(
        ChangeDelta::parse_str("schema = 1\n", &change)
            .unwrap()
            .operations()
            .is_empty()
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-FIELD-RULES")]
fn delta_refuses_each_kind_naming_operation_and_key() {
    use DeltaErrorKind::*;
    let change = change();
    let r = |t: &str| ChangeDelta::parse_str(t, &change).unwrap_err();
    let o = |body: &str| format!("schema = 1\n[[operation]]\n{body}");
    for (input, kind, op, key) in [
        (
            "schema = 1\n[[operation]\n".to_owned(),
            Syntax,
            "document",
            "document",
        ),
        (
            "schema = 2\n".to_owned(),
            UnknownEpoch,
            "document",
            "schema",
        ),
        (
            "schema = 1\nextra = 1\n".to_owned(),
            Field,
            "document",
            "extra",
        ),
        (
            o(
                "id = 1\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\n",
            ),
            Syntax,
            "#1",
            "id",
        ),
        (
            o(
                "id = \"op_1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\n",
            ),
            OperationId,
            "op_1",
            "id",
        ),
        (
            format!(
                "{}[[operation]]\nid = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#B\"\n",
                o(
                    "id = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\n"
                )
            ),
            DuplicateId,
            "op-1",
            "id",
        ),
        (
            o(
                "id = \"op-1\"\nclass = \"patch\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\n",
            ),
            Class,
            "op-1",
            "class",
        ),
        (
            o(
                "id = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\nowner = \"x\"\n",
            ),
            Field,
            "op-1",
            "owner",
        ),
        (
            o(
                "id = \"op-1\"\nclass = \"replace\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\n",
            ),
            Field,
            "op-1",
            "payload",
        ),
        (
            o(
                "id = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\npayload = \"payload/a.xml\"\n",
            ),
            Field,
            "op-1",
            "payload",
        ),
        (
            o(
                "id = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha@1.0.0/common/SESSION#A\"\n",
            ),
            Target,
            "op-1",
            "target",
        ),
        (
            o(
                "id = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.other/beta/common/SESSION#A\"\n",
            ),
            Target,
            "op-1",
            "target",
        ),
        (
            o(
                "id = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A.B\"\n",
            ),
            Target,
            "op-1",
            "target",
        ),
        (
            o(
                "id = \"op-1\"\nclass = \"move\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\nparent = \"spec://org.fixture/alpha/common/OTHER#B\"\n",
            ),
            Target,
            "op-1",
            "parent",
        ),
        (
            o(
                "id = \"op-1\"\nclass = \"rename\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\nto_key = \" B\"\n",
            ),
            Field,
            "op-1",
            "to_key",
        ),
        (
            o(
                "id = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\nbase = \"absent\"\n",
            ),
            Base,
            "op-1",
            "base",
        ),
        (
            o(
                "id = \"op-1\"\nclass = \"add\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\nparent = \"spec://org.fixture/alpha/common/SESSION\"\nbase = \"sha256:00\"\npayload = \"payload/a.xml\"\n",
            ),
            Base,
            "op-1",
            "base",
        ),
        (
            o(
                "id = \"op-1\"\nclass = \"retext\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\npayload = \"payloads/a.xml\"\n",
            ),
            Payload,
            "op-1",
            "payload",
        ),
        (
            format!(
                "{}[[operation]]\nid = \"op-2\"\nclass = \"retext\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#B\"\npayload = \"payload/a.xml\"\n",
                o(
                    "id = \"op-1\"\nclass = \"retext\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#A\"\npayload = \"payload/a.xml\"\n"
                )
            ),
            Payload,
            "op-2",
            "payload",
        ),
    ] {
        let error = r(&input);
        assert_eq!(
            (error.kind, error.operation.as_str(), error.key.as_str()),
            (kind, op, key),
            "{input}"
        );
        if kind == OperationId {
            assert!(error.to_string().starts_with("violates REQ spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-READ-REFUSALS: operation-id refusal at operation op_1 key id"));
        }
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-FIELD-RULES")]
fn delta_class_and_pin_words_round_trip() {
    for c in OperationClass::ALL {
        assert_eq!(OperationClass::parse(c.as_str()), Some(c));
    }
    assert_eq!(OperationClass::parse("Add"), None);
    assert_eq!(
        BasePin::Digest("sha256:x".into()).as_wire(),
        Some("sha256:x")
    );
}
