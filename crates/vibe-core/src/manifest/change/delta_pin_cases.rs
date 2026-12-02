//! Byte-preserving pin proposals for authored delta operations.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND");
use super::delta_cases::change;
use super::*;

const TEXT: &str = r###"# Pins written by vibe change pin.
schema = 1

[[operation]]
id = "op-1"
class = "replace"
target = "spec://org.fixture/alpha/common/SESSION#IDLE-TIMEOUT" # the timeout rule
payload = "payload/op-1.xml"

[[operation]]
id = "op-2"
class = "remove"
target = "spec://org.fixture/alpha/common/SESSION#LEGACY-GRACE"
base = "sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"

  [[operation]]
  id = "op-3"
  class = "add"
  target = "spec://org.fixture/alpha/common/SESSION#REMEMBER-ME"
  parent = "spec://org.fixture/alpha/common/SESSION#REQUIREMENTS"
  payload = "payload/op-3.xml"
"###;

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND")]
fn pins_are_inserted_after_the_target_line_and_replaced_in_place() {
    let c = format!("sha256:{}", "c".repeat(64));
    let d = format!("sha256:{}", "d".repeat(64));
    let plan = plan_delta_pins(
        TEXT,
        &change(),
        &[
            DeltaPin {
                operation: "op-3",
                base: "absent",
            },
            DeltaPin {
                operation: "op-2",
                base: &d,
            },
            DeltaPin {
                operation: "op-1",
                base: &c,
            },
        ],
    )
    .unwrap();
    let expected = TEXT
        .replacen(
            "# the timeout rule\n",
            &format!("# the timeout rule\nbase = \"{c}\"\n"),
            1,
        )
        .replacen(&format!("sha256:{}", "b".repeat(64)), &d, 1)
        .replacen(
            "#REMEMBER-ME\"\n",
            "#REMEMBER-ME\"\n  base = \"absent\"\n",
            1,
        );
    assert_eq!(plan.before, TEXT);
    assert_eq!(plan.after, expected);
    assert_eq!(plan.edits.len(), 3);
    assert_eq!(
        ChangeDelta::parse_str(&plan.after, &change())
            .unwrap()
            .operations()[2]
            .base,
        BasePin::Absent
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND")]
fn pins_keep_crlf_endings_and_skip_unchanged_values() {
    let text = "schema = 1\r\n\r\n[[operation]]\r\nid = \"op-1\"\r\nclass = \"remove\"\r\ntarget = \"spec://org.fixture/alpha/common/SESSION#LEGACY-GRACE\"\r\n";
    let c = format!("sha256:{}", "c".repeat(64));
    let pins = [DeltaPin {
        operation: "op-1",
        base: &c,
    }];
    let plan = plan_delta_pins(text, &change(), &pins).unwrap();
    assert_eq!(plan.after, format!("{text}base = \"{c}\"\r\n"));
    let same = plan_delta_pins(&plan.after, &change(), &pins).unwrap();
    assert!(same.edits.is_empty());
    assert_eq!(same.after, same.before);
    let u = text.trim_end_matches("\r\n").replace("\r\n", "\n");
    assert_eq!(
        plan_delta_pins(&u, &change(), &pins).unwrap().after,
        format!("{u}\nbase = \"{c}\"")
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND")]
fn pins_refuse_an_unknown_operation() {
    let err = plan_delta_pins(
        TEXT,
        &change(),
        &[DeltaPin {
            operation: "op-9",
            base: "absent",
        }],
    )
    .unwrap_err();
    assert_eq!(err.kind, DeltaErrorKind::OperationId);
    assert_eq!(err.operation, "op-9");
    assert_eq!(err.key, "id");
    let err = plan_delta_pins(
        TEXT,
        &change(),
        &[DeltaPin {
            operation: "op-1",
            base: "absent",
        }],
    )
    .unwrap_err();
    assert_eq!(err.kind, DeltaErrorKind::Base);
}
