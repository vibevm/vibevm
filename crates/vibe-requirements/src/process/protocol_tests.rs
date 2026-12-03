specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#GATES-DO-NOT-CHANGE-STATE");
use super::*;
use std::collections::BTreeMap;

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut entries = BTreeMap::new();
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        let children = fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("cannot list snapshot directory {}: {e}", dir.display()));
        for entry in children {
            let path = entry
                .unwrap_or_else(|e| panic!("cannot read entry in {}: {e}", dir.display()))
                .path();
            let bytes = if path.is_dir() {
                dirs.push(path.clone());
                None
            } else {
                Some(
                    fs::read(&path)
                        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display())),
                )
            };
            entries.insert(path, bytes);
        }
    }
    entries
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#GATES-DO-NOT-CHANGE-STATE")]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#GATE-OBSERVATION")]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#GATES-ARE-READ-ONLY")]
fn gate_protocol_keeps_presence_and_v1_bytes() {
    check_builtin();
    let tmp = project("");
    let root = tmp.path();
    let dir = root.join(native(&format!("changes/{NATIVE_ID}")));
    write(&dir, "change.toml", CHANGE);
    write(&dir, "delta.toml", "[[malformed");
    let before = snapshot(root);
    let builtin = process_status(root, NATIVE_ID, true).unwrap();
    assert_eq!(builtin.gates, Some(vec![]));
    assert_eq!(snapshot(root), before);

    write(&dir, "change.toml", &format!("{CHANGE}\nprocess='desk'\n"));
    write(&dir, "note.md", "# Note\n");
    write(&dir, "review.md", "");
    let definition = r#"schema=1
name="desk"
[[artifact]]
id="note"
patterns=["note.md"]
[[artifact]]
id="base"
patterns=["base.md"]
[[artifact]]
id="next"
patterns=["next.md"]
needs=["base"]
"#;
    write(root, DESK_PATH, definition);
    let before = snapshot(root);
    let plain = process_status(root, NATIVE_ID, false).unwrap();
    assert_eq!(plain.protocol, PROCESS_STATUS_PROTOCOL);
    assert!(plain.gates.is_none());
    assert_eq!(snapshot(root), before);
    let gates = r#"[[gate]]
id="why"
kind="no-open-questions"
[[gate]]
id="body"
kind="non-empty-artifact"
artifact="note"
[[gate]]
id="proof"
kind="review-recorded"
pattern="review.md"
"#;
    write(root, DESK_PATH, &format!("{definition}{gates}"));
    let before = snapshot(root);
    let observed = process_status(root, NATIVE_ID, false).unwrap();
    assert_eq!(observed.protocol, PROCESS_STATUS_PROTOCOL_V2);
    assert_eq!(observed.artifacts, plain.artifacts);
    let rows = &observed.artifacts;
    assert_row(&rows[0], "note", ArtifactState::Done, &["note.md"], &[]);
    assert_row(&rows[1], "base", ArtifactState::Ready, &[], &[]);
    assert_row(&rows[2], "next", ArtifactState::Waiting, &[], &["base"]);
    let expected = format!(
        "{}why not-applicable\nbody unsatisfied\nproof satisfied\n",
        render_text(&plain)
    );
    assert_eq!(render_text(&observed), expected);
    assert_eq!(snapshot(root), before);
}

pub(super) fn check_builtin() {
    let root = project(OPENSPEC_ROW);
    write(
        root.path(),
        "openspec/changes/remember-me/proposal.md",
        "# Remember me\n",
    );
    write(
        root.path(),
        "openspec/changes/remember-me/specs/session/spec.md",
        "## ADDED Requirements\n",
    );
    let before = snapshot(root.path());
    let status = process_status(root.path(), "remember-me", false)
        .unwrap_or_else(|e| panic!("cannot read built-in status: {e}"));
    assert_builtin_bytes(&status);
    let v2 = process_status(root.path(), "remember-me", true)
        .unwrap_or_else(|e| panic!("cannot read built-in gate status: {e}"));
    assert_eq!(v2.protocol, PROCESS_STATUS_PROTOCOL_V2);
    assert_eq!(v2.gates, Some(vec![]));
    assert_eq!(v2.artifacts, status.artifacts);
    assert_eq!(render_text(&v2), render_text(&status));
    assert!(
        serde_json::to_string(&v2)
            .unwrap()
            .ends_with(r#"],"gates":[]}"#)
    );
    assert_eq!(snapshot(root.path()), before);
}
