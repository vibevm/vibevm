//! Text edits and the in-memory post-verify of a fold (PROP-081 §8).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#TEXT-EDIT-RULES");

use vibe_core::manifest::change::OperationClass;
use vibe_dialect::{
    Lowered, LoweredDocument, LoweringRecipe, PlannedDigest, PlannedOperation, RecipeId, Severity,
    SourceFile, SourceTree, Space, TextEdit, apply_edits, patch_backend, verify_patch,
};
use vibe_specdoc::doc::Section;
use vibe_specdoc::{from_xml, unit_digest};

const A: &[u8] = b"Hello world\n";

const BASE: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title>Session</title>\n",
    "  <RULES title=\"Rules\">\n",
    "    <IDLE title=\"Idle\">\n",
    "      <p>Ends after 15 minutes.</p>\n",
    "      <KEPT title=\"Kept\">\n",
    "        <p>A request keeps it.</p>\n",
    "      </KEPT>\n",
    "    </IDLE>\n",
    "    <GRACE title=\"Grace\">\n",
    "      <p>Grace of 5 minutes.</p>\n",
    "    </GRACE>\n",
    "    <LOGOUT title=\"Logout\">\n",
    "      <p>Ends on request.</p>\n",
    "    </LOGOUT>\n",
    "    <OLD title=\"Old\">\n",
    "      <status stage=\"spec\" state=\"void\"/>\n",
    "    </OLD>\n",
    "  </RULES>\n",
    "  <LIMITS title=\"Limits\">\n",
    "    <p>Three sessions at most.</p>\n",
    "  </LIMITS>\n",
    "</spec>\n",
);

/// A test edition: every `docs/<name>.xml` file is a native XML document `<name>`.
struct XmlEdition;

impl LoweringRecipe for XmlEdition {
    fn id(&self) -> RecipeId {
        RecipeId {
            dialect: "xml-test",
            edition: "1.0",
            revision: 1,
        }
    }
    fn lower(&self, input: &SourceTree) -> Lowered {
        let mut lowered = Lowered::default();
        for file in &input.files {
            let Some(path) = file
                .path
                .strip_prefix("docs/")
                .and_then(|rest| rest.strip_suffix(".xml"))
            else {
                continue;
            };
            let Ok(doc) = from_xml(std::str::from_utf8(&file.bytes).unwrap_or_default()) else {
                continue;
            };
            lowered.documents.push(LoweredDocument {
                fact_origins: Vec::new(),
                path: path.to_string(),
                space: Space::Baseline,
                change: None,
                source: file.path.clone(),
                doc,
                units: Vec::new(),
            });
        }
        lowered
    }
}

fn tree(files: &[(&str, &[u8])]) -> SourceTree {
    SourceTree {
        files: files
            .iter()
            .map(|(path, bytes)| SourceFile {
                path: path.to_string(),
                bytes: bytes.to_vec(),
            })
            .collect(),
    }
}

fn edit(path: &str, start: usize, end: usize, replacement: &[u8]) -> TextEdit {
    TextEdit {
        path: path.to_string(),
        start,
        end,
        replacement: replacement.to_vec(),
    }
}

fn texts(tree: &SourceTree) -> Vec<(&str, &str)> {
    tree.files
        .iter()
        .map(|file| {
            (
                file.path.as_str(),
                std::str::from_utf8(&file.bytes).unwrap(),
            )
        })
        .collect()
}

/// `file: message` of every refusal; every refusal is an Error `invalid-text-edit` without lines.
fn refusal(files: &[(&str, &[u8])], edits: &[TextEdit]) -> Vec<String> {
    let diagnostics = apply_edits(&tree(files), edits).unwrap_err();
    for diagnostic in &diagnostics {
        assert_eq!(diagnostic.severity, Severity::Error);
        assert_eq!(diagnostic.code, "invalid-text-edit");
        assert_eq!((diagnostic.start_line, diagnostic.end_line), (None, None));
        assert_eq!(
            (diagnostic.address.as_deref(), diagnostic.fix.as_deref()),
            (None, None)
        );
    }
    diagnostics
        .into_iter()
        .map(|diagnostic| {
            format!(
                "{}: {}",
                diagnostic.file.unwrap_or_default(),
                diagnostic.message
            )
        })
        .collect()
}

fn find<'a>(sections: &'a [Section], id: &str) -> Option<&'a Section> {
    sections.iter().find_map(|section| {
        if section.id.as_deref() == Some(id) {
            Some(section)
        } else {
            find(&section.sections, id)
        }
    })
}

fn digest(xml: &str, id: &str) -> String {
    unit_digest(find(&from_xml(xml).unwrap().sections, id).unwrap())
}

fn op(class: OperationClass, target: &str, parent: Option<&str>) -> PlannedOperation {
    PlannedOperation {
        id: format!("op-{}-{}", class.as_str(), target.to_lowercase()),
        class,
        document: "session".to_string(),
        target: target.to_string(),
        parent: parent.map(str::to_string),
        to_key: None,
        reason: None,
        heir: None,
        payload: None,
        source: "docs/session.xml".to_string(),
        start_line: 1,
        end_line: 1,
    }
}

/// The messages of the mismatches when `docs/session.xml` changes from `BASE` to `text`.
fn verify(text: &str, operations: &[PlannedOperation], planned: &[(&str, String)]) -> Vec<String> {
    let input = tree(&[("docs/session.xml", BASE.as_bytes())]);
    let planned: Vec<PlannedDigest> = planned
        .iter()
        .map(|(id, digest)| PlannedDigest {
            document: "session".to_string(),
            id: id.to_string(),
            digest: digest.clone(),
        })
        .collect();
    let verification = verify_patch(
        &XmlEdition,
        &input,
        &XmlEdition.lower(&input),
        &[edit("docs/session.xml", 0, BASE.len(), text.as_bytes())],
        operations,
        &planned,
    )
    .unwrap();
    assert_eq!(verification.edited.files[0].bytes, text.as_bytes());
    assert_eq!(verification.lowered.documents[0].path, "session");
    for mismatch in &verification.mismatches {
        assert_eq!(
            (mismatch.severity, mismatch.code, mismatch.file.as_deref()),
            (
                Severity::Error,
                "post-verify-mismatch",
                Some("docs/session.xml")
            )
        );
    }
    verification
        .mismatches
        .into_iter()
        .map(|mismatch| mismatch.message)
        .collect()
}

fn held() -> String {
    BASE.replace("Ends after 15 minutes.", "Ends after 10 minutes.")
        .replace("A request keeps it.", "A request within 10 minutes keeps it.")
        .replace(
            "      <p>Grace of 5 minutes.</p>\n",
            "      <status stage=\"spec\" state=\"void\"/>\n",
        )
        .replace(
            "    <LOGOUT title=\"Logout\">\n      <p>Ends on request.</p>\n    </LOGOUT>\n",
            "    <EXIT title=\"Logout\">\n      <p>Ends on request.</p>\n    </EXIT>\n    <LOGOUT title=\"Logout\">\n      <status stage=\"spec\" state=\"void\"/>\n    </LOGOUT>\n",
        )
}

#[test]
fn edits_apply_from_the_end_and_create_files() {
    let input = tree(&[("b.md", b"Bye\n".as_slice()), ("a.md", A)]);
    let edited = apply_edits(
        &input,
        &[
            edit("a.md", 6, 11, b"there"),
            edit("c.md", 0, 0, b"New\n"),
            edit("a.md", 0, 0, b"Oh. "),
        ],
    )
    .unwrap();
    assert_eq!(
        texts(&edited),
        [
            ("a.md", "Oh. Hello there\n"),
            ("b.md", "Bye\n"),
            ("c.md", "New\n")
        ]
    );
    assert_eq!(
        texts(&apply_edits(&input, &[]).unwrap()),
        [("a.md", "Hello world\n"), ("b.md", "Bye\n")]
    );
}

#[test]
fn a_broken_rule_refuses_every_edit() {
    let files: &[(&str, &[u8])] = &[("a.md", A), ("e.md", b"\xC3\xA9\n".as_slice())];
    for (edits, expected) in [
        (
            vec![edit("a.md", 5, 3, b"")],
            "a.md: the edit 5..3 of `a.md` does not lie inside the file of 12 bytes",
        ),
        (
            vec![edit("a.md", 0, 13, b"")],
            "a.md: the edit 0..13 of `a.md` does not lie inside the file of 12 bytes",
        ),
        (
            vec![edit("e.md", 1, 2, b"")],
            "e.md: the edit 1..2 of `e.md` does not start and end on UTF-8 character boundaries",
        ),
        (
            vec![edit("a.md", 0, 5, b"x"), edit("a.md", 3, 8, b"y")],
            "a.md: the edits 0..5 and 3..8 of `a.md` overlap",
        ),
        (
            vec![edit("a.md", 2, 4, b"y"), edit("a.md", 2, 2, b"x")],
            "a.md: the edits 2..2 and 2..4 of `a.md` overlap",
        ),
        (
            vec![edit("new.md", 0, 1, b"x")],
            "new.md: the edit 0..1 creates `new.md`, so it must be the only edit of that path and span 0..0",
        ),
        (
            vec![edit("a.md", 0, 1, b"\xFF")],
            "a.md: `a.md` is not valid UTF-8 after the edits",
        ),
    ] {
        assert_eq!(refusal(files, &edits), [expected.to_string()]);
    }
    assert_eq!(
        refusal(files, &[edit("e.md", 1, 2, b""), edit("a.md", 5, 3, b"")]),
        [
            "a.md: the edit 5..3 of `a.md` does not lie inside the file of 12 bytes".to_string(),
            "e.md: the edit 1..2 of `e.md` does not start and end on UTF-8 character boundaries"
                .to_string(),
        ]
    );
}

#[test]
fn verify_patch_holds_the_plan_and_reports_each_difference() {
    let held = held();
    let operations = [
        op(OperationClass::Rename, "LOGOUT", None),
        op(OperationClass::Remove, "GRACE", None),
        op(OperationClass::Replace, "IDLE", None),
    ];
    let planned = [
        ("IDLE", digest(&held, "IDLE")),
        ("EXIT", digest(&held, "EXIT")),
    ];
    assert!(verify(&held, &operations, &planned).is_empty());
    let wrong = [
        ("IDLE", format!("sha256:{}", "0".repeat(64))),
        ("EXIT", digest(&held, "EXIT")),
    ];
    assert_eq!(
        verify(&held, &operations, &wrong),
        ["the unit `IDLE` of `session` does not have the planned digest after the edits"]
    );
    let grace_kept = held.replace(
        "    <GRACE title=\"Grace\">\n      <status stage=\"spec\" state=\"void\"/>\n",
        "    <GRACE title=\"Grace\">\n      <p>Grace of 5 minutes.</p>\n",
    );
    assert_eq!(
        verify(&grace_kept, &operations, &planned),
        ["the unit `GRACE` of `session` is still live after the edits"]
    );
    let limits_changed = held.replace("Three sessions at most.", "Four sessions at most.");
    assert_eq!(
        verify(&limits_changed, &operations, &planned),
        ["the unit `LIMITS` of `session` changed although no operation touches it"]
    );
}

#[test]
fn a_move_affects_both_parents_and_a_broken_edit_is_refused() {
    let moved = BASE
        .replace("      <KEPT title=\"Kept\">\n        <p>A request keeps it.</p>\n      </KEPT>\n", "")
        .replace(
            "    <p>Three sessions at most.</p>\n",
            "    <p>Three sessions at most.</p>\n    <KEPT title=\"Kept\">\n      <p>A request keeps it.</p>\n    </KEPT>\n",
        );
    let operations = [op(OperationClass::Move, "KEPT", Some("LIMITS"))];
    assert!(verify(&moved, &operations, &[("KEPT", digest(&moved, "KEPT"))]).is_empty());
    let input = tree(&[("docs/session.xml", BASE.as_bytes())]);
    let refused = verify_patch(
        &XmlEdition,
        &input,
        &XmlEdition.lower(&input),
        &[edit("docs/session.xml", 0, BASE.len() + 1, b"")],
        &operations,
        &[],
    )
    .unwrap_err();
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].code, "invalid-text-edit");
    assert!(patch_backend("speckit", "1.4").is_none());
    assert!(patch_backend("openspec", "9.9").is_none());
    assert!(patch_backend("unknown", "1.0").is_none());
}
