//! Current documents and the namespace of unit and fact IDs.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#LIVE-UNIT");
use super::*;
use std::fs;

const CHANGE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../formats/corpora/change-manifest/e1/valid/representative.toml"
));
const REMOVE: &str = "schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#LEGACY-GRACE\"\n";

pub(super) fn project(delta: &str, payloads: &[(&str, &str)], session: &str) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let specs = root.path().join(vibe_core::layout::current_specs_root());
    let change = specs.join("changes").join(ID);
    fs::create_dir_all(specs.join("common")).unwrap();
    fs::create_dir_all(change.join("payload")).unwrap();
    fs::write(
        root.path().join("vibe.toml"),
        "[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n",
    )
    .unwrap();
    fs::write(specs.join("common/SESSION.xml"), session).unwrap();
    fs::write(change.join("change.toml"), CHANGE).unwrap();
    fs::write(
        change.join("intent.md"),
        "# Intent\n@fact:INTENT Shared intent.\n",
    )
    .unwrap();
    fs::write(
        change.join("acceptance.md"),
        "# Acceptance\n@fact:ACCEPT Local criterion.\n",
    )
    .unwrap();
    fs::write(change.join("delta.toml"), delta).unwrap();
    for (name, text) in payloads {
        fs::write(change.join("payload").join(name), text).unwrap();
    }
    root
}

pub(super) fn load(root: &tempfile::TempDir) -> (ChangeModel, DocumentSet) {
    let selected = vibe_workspace::Workspace::discover_selected(root.path()).unwrap();
    let model = read_change_model(&selected, ID).unwrap();
    let docs = read_documents(&selected, &model).unwrap();
    (model, docs)
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#LIVE-UNIT")]
fn documents_of_targets_and_parents_are_read_once() {
    let (_, docs) = load(&project(REMOVE, &[], SESSION));
    assert_eq!(docs.documents.len(), 1);
    let session = docs.get("common/SESSION").unwrap();
    assert_eq!(session.path, "vibevm/vibespecs/common/SESSION.xml");
    assert_eq!(session.form, DocumentForm::Xml);
    assert_eq!(session.bytes, SESSION.as_bytes());
    assert!(docs.live_unit(&format!("{ADDR}#IDLE-TIMEOUT")).is_some());
    assert!(docs.section(&format!("{ADDR}#REMEMBER-ME")).is_none());
    assert!(docs.is_taken(&format!("{ADDR}#REQUIREMENTS")));
    assert_eq!(
        docs.parent_of(&format!("{ADDR}#IDLE-TIMEOUT")),
        Some(Some("REQUIREMENTS".into()))
    );
    assert_eq!(docs.parent_of(&format!("{ADDR}#REQUIREMENTS")), Some(None));
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#LIVE-UNIT")]
fn tombstones_and_facts_are_taken_but_not_live() {
    let session = SESSION.replace("    <LOGOUT title=\"Logout\" kind=\"req\" key=\"Logout\">\n", "    <OLD-GRACE title=\"Old grace\">\n      <status stage=\"spec\" state=\"void\"/>\n    </OLD-GRACE>\n    <LOGOUT title=\"Logout\" kind=\"req\" key=\"Logout\">\n").replace("<p>The system SHALL end a session on request.</p>","<p><GRACE-NOTE fact=\"true\">Grace note.</GRACE-NOTE></p>");
    let (_, docs) = load(&project(REMOVE, &[], &session));
    let tombstone = format!("{ADDR}#OLD-GRACE");
    let fact = format!("{ADDR}#GRACE-NOTE");
    assert!(docs.section(&tombstone).is_some());
    for address in [tombstone, fact] {
        assert!(docs.live_unit(&address).is_none());
        assert!(docs.is_taken(&address));
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#LIVE-UNIT")]
fn markdown_documents_are_read_and_pairs_refused() {
    let root = project(
        &REMOVE.replace("SESSION#LEGACY-GRACE", "LOGIN#LOCKOUT"),
        &[],
        SESSION,
    );
    let common = root
        .path()
        .join(vibe_core::layout::current_specs_root())
        .join("common");
    fs::write(
        common.join("LOGIN.md"),
        "# Login\n\n## Lockout {#LOCKOUT}\n\nThe system SHALL lock an account after 5 failures.\n",
    )
    .unwrap();
    let (model, docs) = load(&root);
    assert_eq!(
        docs.get("common/LOGIN").unwrap().form,
        DocumentForm::Markdown
    );
    assert!(
        docs.live_unit("spec://org.fixture/alpha/common/LOGIN#LOCKOUT")
            .is_some()
    );
    fs::write(common.join("LOGIN.xml"), SESSION).unwrap();
    let selected = vibe_workspace::Workspace::discover_selected(root.path()).unwrap();
    assert!(matches!(
        read_documents(&selected, &model),
        Err(ModelError::Document {
            reason: "one document has both an XML and a Markdown file",
            ..
        })
    ));
}

pub(super) const ID: &str = "chg-0123456789abcdef0123456789abcdef";
pub(super) const ADDR: &str = "spec://org.fixture/alpha/common/SESSION";
pub(super) const SESSION: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<spec xmlns="https://vibevm.org/spec/1">
  <title>Session</title>
  <REQUIREMENTS title="Requirements">
    <IDLE-TIMEOUT title="Idle timeout" kind="req" key="Idle timeout">
      <p>The system SHALL end a session after 30 minutes without activity.</p>
      <ACTIVE-SESSION-IS-KEPT title="Active session is kept" kind="scenario" key="Active session is kept">
        <p>WHEN a request arrives within 30 minutes THEN the session stays open.</p>
      </ACTIVE-SESSION-IS-KEPT>
      <SESSION-ENDS-WHEN-IDLE title="Session ends when idle" kind="scenario" key="Session ends when idle">
        <p>WHEN no request arrives for 30 minutes THEN the session ends.</p>
      </SESSION-ENDS-WHEN-IDLE>
    </IDLE-TIMEOUT>
    <LEGACY-GRACE title="Legacy grace" kind="req" key="Legacy grace">
      <p>The system SHALL keep a grace period of 5 minutes.</p>
    </LEGACY-GRACE>
    <LOGOUT title="Logout" kind="req" key="Logout">
      <p>The system SHALL end a session on request.</p>
    </LOGOUT>
  </REQUIREMENTS>
</spec>
"#;
