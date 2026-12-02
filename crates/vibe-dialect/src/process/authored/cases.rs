specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-SCHEMA");

use super::*;

const DESK: &str = "schema=1\nname='desk'\n[[artifact]]\nid='notes'\nrole='work'\n[[gate]]\nid='notes'\nkind='non-empty-artifact'\nartifact='notes'\n";

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-SCHEMA")]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-PATTERNS")]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-READER")]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-CYCLE")]
fn authored_reader_precedence_and_native_roles() {
    let read = |s: &str| parse("desk", s, Some(&[]));
    let p = read(DESK).unwrap();
    assert!(p.artifacts[0].patterns.is_empty());
    assert_eq!(p.artifacts[0].id, p.gates[0].id);
    assert!(
        matches!(&p.gates[0].kind, GateKind::NonEmptyArtifact {artifact} if artifact == "notes")
    );
    let paths = ["custom/one.md", "custom/two.md"];
    let docs = paths.map(|path| ChangeDocument {
        role: ChangeDocumentRole::Work,
        path: path.into(),
        input: true,
        normative: true,
    });
    assert_eq!(
        parse("desk", DESK, Some(&docs)).unwrap().artifacts[0].patterns,
        paths.map(literal)
    );
    assert_eq!(parse("desk", DESK, None).unwrap_err().code, "bad-pattern");
    let reject = |text: &str, code, field| {
        let err = read(text).unwrap_err();
        assert_eq!((err.code, err.field.as_str()), (code, field), "{text}");
    };
    // Keep each pair of competing defects on one row.
    #[rustfmt::skip]
    const CASES: &[(&str, &str, &str, &str)] = &[
        ("schema=1", "schema=2\nextra=true", "unknown-epoch", "schema"),
        ("schema=1\nname='desk'", "schema=2\nname=0", "syntax", "name"),
        ("[[gate]]", "zeta=0\nalpha=1\n[[artifact]]\nid='notes'\n[[gate]]", "unknown-field", "artifact[0].zeta"),
        ("[[gate]]", "alpha=0\nzeta=1\n[[gate]]", "unknown-field", "artifact[0].alpha"),
        ("[[gate]]", "[[artifact]]\nid='notes'\n[[gate]]", "duplicate-id", "artifact[1].id"),
        ("role='work'", "role='invalid'", "bad-pattern", "artifact[0].role"),
        ("role='work'", "needs=[1]", "syntax", "artifact[0].needs"),
        ("kind='non-empty-artifact'", "", "bad-gate", "gate[0].kind"),
        ("artifact='notes'", "artifact='absent'\nextra=false", "bad-gate", "gate[0].extra"),
        ("role='work'", "role='work'\nneeds=['notes','lost']", "dangling-reference", "artifact[0].needs"),
        ("role='work'", "role='work'\nneeds=['notes']", "process-cycle", "notes"),
    ];
    for &(from, to, code, field) in CASES {
        reject(&DESK.replace(from, to), code, field);
    }
    let bad_gate = DESK.replace("kind='non-empty-artifact'", "kind='unknown'");
    reject(
        &bad_gate.replace("role='work'", "patterns=[]"),
        "bad-pattern",
        "artifact[0].patterns",
    );
    assert_eq!(
        parse("con", &DESK.replace("desk", "con"), None)
            .unwrap_err()
            .field,
        "name"
    );
    let duplicate = read(&DESK.replace("schema=1", "schema=2\nschema=1")).unwrap_err();
    assert_eq!(duplicate.code, "syntax");
    assert!(duplicate.field.contains("schema"));
    let review = DESK.replace("non-empty-artifact", "review-recorded");
    for ext in [":bad", "a/b", "a\\\\b", "md.", "md ", "x\\u0007y", "*"] {
        let glob = format!("\"docs/**/*.{ext}\"");
        reject(
            &DESK.replace("role='work'", &format!("patterns=[{glob}]")),
            "bad-pattern",
            "artifact[0].patterns",
        );
        reject(
            &review.replace("artifact='notes'", &format!("pattern={glob}")),
            "bad-gate",
            "gate[0].pattern",
        );
    }
    let mut diamond = String::from("schema=1\nname='desk'\n");
    for (id, needs) in [("a", "'b','c'"), ("b", "'d'"), ("c", "'d'"), ("d", "")] {
        diamond.push_str(&format!(
            "[[artifact]]\nid='{id}'\npatterns=['docs/**/*.md']\nneeds=[{needs}]\n"
        ));
    }
    assert_eq!(parse("desk", &diamond, None).unwrap().artifacts.len(), 4);
}
