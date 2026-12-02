specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#GATE-KINDS");

use super::*;

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#GATE-KINDS")]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#GATE-OBSERVATION")]
fn pure_gate_evidence_matrix() {
    fn report_member<T: std::fmt::Debug + Clone + PartialEq + Eq + serde::Serialize>() {}
    report_member::<GateObservation>();
    report_member::<GateStatus>();

    use GateEvidence::{Content, Pins, Questions, Review};
    use GateStatus::{NotApplicable, Satisfied, Unsatisfied};
    let good = [("one".into(), true), ("two".into(), true)];
    let mixed = [("z".into(), false), ("m".into(), true), ("a".into(), false)];
    for (evidence, kind, status, detail) in [
        (
            Questions(None),
            "no-open-questions",
            NotApplicable,
            "no native question model",
        ),
        (
            Questions(Some(&[])),
            "no-open-questions",
            NotApplicable,
            "no questions",
        ),
        (
            Questions(Some(&good)),
            "no-open-questions",
            Satisfied,
            "answered: 2",
        ),
        (
            Questions(Some(&mixed)),
            "no-open-questions",
            Unsatisfied,
            "unanswered: z, a",
        ),
        (
            Pins(PinEvidence::NonNative),
            "pins-fresh",
            NotApplicable,
            "no native delta",
        ),
        (
            Pins(PinEvidence::Absent),
            "pins-fresh",
            NotApplicable,
            "delta.toml absent",
        ),
        (
            Pins(PinEvidence::Rows(&[])),
            "pins-fresh",
            NotApplicable,
            "no operations",
        ),
        (
            Pins(PinEvidence::Rows(&good)),
            "pins-fresh",
            Satisfied,
            "fresh: 2",
        ),
        (
            Pins(PinEvidence::Rows(&mixed)),
            "pins-fresh",
            Unsatisfied,
            "not fresh: z, a",
        ),
        (
            Review {
                pattern: "reviews/**",
                first: Some("reviews/a"),
            },
            "review-recorded",
            Satisfied,
            "matched: reviews/a",
        ),
        (
            Review {
                pattern: "reviews/**",
                first: None,
            },
            "review-recorded",
            Unsatisfied,
            "no match: reviews/**",
        ),
        (
            Content {
                artifact: "intent",
                first: None,
            },
            "non-empty-artifact",
            NotApplicable,
            "artifact intent not done",
        ),
    ] {
        let observation = observe("gate", evidence);
        assert_eq!(observation.id, "gate");
        assert_eq!(observation.kind, kind);
        assert_eq!(observation.status, status);
        assert_eq!(observation.detail, detail);

        let status_text = match status {
            NotApplicable => "not-applicable",
            Satisfied => "satisfied",
            Unsatisfied => "unsatisfied",
        };
        assert_eq!(
            serde_json::to_string(&observation).unwrap(),
            format!(
                r#"{{"id":"gate","kind":"{kind}","status":"{status_text}","detail":"{detail}"}}"#
            )
        );
    }

    let xml: &[u8] = b"<?xml version=\"1.0\"?>\n<!-- line one\nline two -->\n";
    let with_body = [xml, b"x"].concat();
    for (bytes, status) in [
        (xml, Unsatisfied),
        (with_body.as_slice(), Satisfied),
        (
            b"  \t# Heading\r\n<!-- ignore --> <!-- this too -->",
            Unsatisfied,
        ),
        (b"", Unsatisfied),
        (&[255], Satisfied),
        (b"<!-- unfinished", Satisfied),
        (b"<?xml unfinished", Satisfied),
        (b"\n# second line", Satisfied),
        (b" # only heading", Unsatisfied),
    ] {
        let observation = observe(
            "body",
            Content {
                artifact: "intent",
                first: Some(("intent.md", bytes)),
            },
        );
        assert_eq!(observation.kind, "non-empty-artifact");
        assert_eq!(observation.status, status, "input {bytes:?}");
        assert_eq!(observation.detail, "artifact intent: intent.md");
    }
}
