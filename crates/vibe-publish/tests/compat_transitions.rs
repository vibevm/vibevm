//! Compatibility classifications and their ordered wire representation.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-CLASSIFICATIONS");

use semver::Version;
use vibe_publish::compat::{
    AnchorState::{Live, Void},
    Release, compare,
};
use vibe_specdoc::UnitKind::Req;

fn key(id: &str) -> String {
    format!("spec://org.acme/auth/D#{id}")
}

fn release(minor: u64) -> Release {
    Release {
        coordinate: "org.acme/auth".into(),
        version: Version::new(1, minor, 0),
        anchors: Default::default(),
    }
}

#[test]
fn full_transition_table() {
    let (mut baseline, mut candidate) = (release(0), release(1));
    let empty = compare(&candidate, &baseline);
    assert!(empty.anchors.is_empty());
    assert_eq!(
        empty.text(),
        "anchor-compat: candidate=org.acme/auth@1.1.0 baseline=org.acme/auth@1.0.0 errors=0 infos=0\n"
    );

    let req = || Some(Live(Some(Req)));
    let plain = || Some(Live(None));
    let void = |id: Option<&str>| Some(Void(id.map(key)));
    for (id, before, after) in [
        ("A", None, req()),
        ("B", None, void(None)),
        ("C", req(), None),
        ("D", plain(), req()),
        ("E", req(), req()),
        ("F", req(), void(None)),
        ("G", void(None), None),
        ("H", void(None), plain()),
        ("I", void(None), void(None)),
        ("J", void(None), void(Some("H"))),
        ("K", void(Some("H")), void(None)),
        ("L", void(Some("H")), void(Some("J"))),
    ]
    .into_iter()
    .rev()
    {
        if let Some(state) = before {
            baseline.anchors.insert(key(id), state);
        }
        if let Some(state) = after {
            candidate.anchors.insert(key(id), state);
        }
    }

    let report = compare(&candidate, &baseline);
    assert_eq!(report.errors(), 3);
    let expected = [
        ("A", "added"),
        ("B", "removed-with-tombstone"),
        ("C", "removed-without-tombstone"),
        ("D", "kind-changed"),
        ("F", "removed-with-tombstone"),
        ("G", "removed-without-tombstone"),
        ("H", "added"),
        ("J", "removed-with-tombstone"),
        ("K", "removed-with-tombstone"),
        ("L", "removed-with-tombstone"),
    ];
    let mut text = String::new();
    let mut rows = Vec::new();
    for (id, classification) in expected {
        let anchor = key(id);
        text.push_str(&format!("{anchor} {classification}\n"));
        let kinds = if id == "D" {
            r#","kind_before":null,"kind_after":"req""#
        } else {
            ""
        };
        rows.push(format!(
            r#"{{"anchor":"{anchor}","classification":"{classification}"{kinds}}}"#
        ));
    }
    text.push_str("anchor-compat: candidate=org.acme/auth@1.1.0 baseline=org.acme/auth@1.0.0 errors=3 infos=7\n");
    assert_eq!(report.text(), text);
    // Serialize within an envelope to check member order without normalizing through a JSON map.
    #[derive(serde::Serialize)]
    struct Envelope<T> {
        report: T,
    }
    assert_eq!(
        serde_json::to_string(&Envelope { report }).unwrap(),
        format!(
            r#"{{"report":{{"protocol":"vibe-anchor-compat/1","candidate":"org.acme/auth@1.1.0","baseline":"org.acme/auth@1.0.0","anchors":[{}]}}}}"#,
            rows.join(",")
        )
    );
}
