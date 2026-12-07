use super::*;
use std::fs;
use vibe_workspace::Workspace;

const ID: &str = "chg-0123456789abcdef0123456789abcdef";
const TEXT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../formats/corpora/change-manifest/e1/valid/representative.toml"
));
const WORK: &str = "schema=1\n[[items]]\nid='work-a'\ntouches=['src/a.rs']\n[[items]]\nid='work-b'\npredecessors=['work-a']\nneeds=[{kind='verification',target='tests/a.rs'}]\n[[items]]\nid='work-c'\ntouches=['src/c.rs']\n";

fn empty_project() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    fs::write(
        root.path().join("vibe.toml"),
        "[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n",
    )
    .unwrap();
    root
}

fn fixture() -> tempfile::TempDir {
    let root = empty_project();
    let dir = root
        .path()
        .join(vibe_core::layout::current_specs_root())
        .join("changes")
        .join(ID);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("change.toml"),
        format!(
            "{TEXT}\n[[documents]]\nrole='work'\npath='work.toml'\nnormative=false\ninput=true\n"
        ),
    )
    .unwrap();
    fs::write(
        dir.join("intent.md"),
        "# Intent\n@fact:INTENT Shared intent.\n",
    )
    .unwrap();
    fs::write(
        dir.join("acceptance.md"),
        "# Acceptance\n@fact:ACCEPT Local criterion.\n",
    )
    .unwrap();
    fs::write(dir.join("work.toml"), WORK).unwrap();
    root
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-REPORT")]
fn show_report_carries_digests_documents_and_work() {
    let root = fixture();
    let sel = Workspace::discover_selected(root.path()).unwrap();
    let report = change_report(&sel, ID).unwrap();
    let a = read_saved_change(&sel.selected_root, ".", None, ID)
        .unwrap()
        .identity_analysis()
        .unwrap();
    assert_eq!(report.protocol, "vibe-change-report/1");
    assert_eq!(report.id, ID);
    assert_eq!(report.title, "Initial user title");
    assert_eq!(report.slug, "first-title");
    assert_eq!(report.selected_node, ".");
    assert_eq!(report.intent_digest, a.intent.digest());
    assert_eq!(report.work_digest, a.work.digest());
    assert_eq!(
        report
            .documents
            .iter()
            .map(|d| (d.role, d.path.as_str(), d.present))
            .collect::<Vec<_>>(),
        [
            ("intent", "intent.md", true),
            ("acceptance", "acceptance.md", true),
            ("closure", "closure.md", false),
            ("work", "work.toml", true)
        ]
    );
    assert!(report.documents[0].normative && report.documents[0].input);
    assert!(!report.documents[3].normative && report.documents[3].input);
    assert_eq!(
        report
            .work
            .iter()
            .map(|w| w.id.as_str())
            .collect::<Vec<_>>(),
        ["work-a", "work-b", "work-c"]
    );
    assert_eq!(report.work[0].touches, ["src/a.rs"]);
    assert_eq!(report.work[1].predecessors, ["work-a"]);
    assert_eq!(
        report.work[1].needs,
        [ChangeNeedRow {
            kind: "verification",
            target: "tests/a.rs".into()
        }]
    );
    assert_eq!(
        serde_json::to_value(&report).unwrap()["protocol"],
        "vibe-change-report/1"
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-REPORT")]
fn list_names_valid_and_invalid_changes() {
    let empty = empty_project();
    let sel = Workspace::discover_selected(empty.path()).unwrap();
    let list = list_changes(&sel).unwrap();
    assert_eq!(list.protocol, "vibe-change-list/1");
    assert!(list.changes.is_empty());
    assert!(
        !empty
            .path()
            .join(vibe_core::layout::current_specs_root())
            .join("changes")
            .exists()
    );

    let root = fixture();
    let invalid = "chg-ffffffffffffffffffffffffffffffff";
    let changes = root
        .path()
        .join(vibe_core::layout::current_specs_root())
        .join("changes");
    fs::create_dir(changes.join(invalid)).unwrap();
    fs::write(changes.join(invalid).join("change.toml"), "not toml").unwrap();
    fs::write(changes.join("README.md"), "x").unwrap();
    let sel = Workspace::discover_selected(root.path()).unwrap();
    assert_eq!(
        list_changes(&sel).unwrap().changes,
        [
            ChangeListRow {
                lifecycle: "open",
                id: ID.into(),
                title: Some("Initial user title".into()),
                valid: true,
                mount: None,
            },
            ChangeListRow {
                lifecycle: "unknown",
                id: invalid.into(),
                title: None,
                valid: false,
                mount: None,
            },
        ]
    );
}
