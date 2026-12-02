//! Native change model, retained payloads and refusal boundaries.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL");
use super::*;
use std::fs;
use vibe_core::manifest::change::{ChangeDelta, DeltaErrorKind, DeltaPayload};
fn directory(root: &tempfile::TempDir) -> std::path::PathBuf {
    root.path()
        .join(vibe_core::layout::current_specs_root())
        .join("changes")
        .join(ID)
}

fn fixture(delta: Option<&str>) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let dir = directory(&root);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        root.path().join("vibe.toml"),
        "[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n",
    )
    .unwrap();
    fs::write(dir.join("change.toml"), TEXT).unwrap();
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
    if let Some(text) = delta {
        fs::create_dir(dir.join("payload")).unwrap();
        fs::write(dir.join("delta.toml"), text).unwrap();
        fs::write(dir.join("payload/op-1.xml"), PAYLOAD_OP1).unwrap();
        fs::write(dir.join("payload/op-3.xml"), PAYLOAD_OP3).unwrap();
    }
    root
}

fn read(root: &tempfile::TempDir) -> Result<ChangeModel, ModelError> {
    read_change_model(
        &vibe_workspace::Workspace::discover_selected(root.path()).unwrap(),
        ID,
    )
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-PAYLOAD")]
fn model_reads_operations_payload_and_identity() {
    let root = fixture(Some(DELTA));
    let model = read(&root).unwrap();
    assert_eq!(model.id, ID);
    assert_eq!(
        model
            .operations
            .iter()
            .map(|op| op.id.as_str())
            .collect::<Vec<_>>(),
        ["op-1", "op-2", "op-3", "op-4"]
    );
    assert_eq!(model.payload.len(), 2);
    let op1 = model.payload_of("op-1").unwrap();
    assert_eq!(op1.path, "payload/op-1.xml");
    assert_eq!(op1.bytes, PAYLOAD_OP1.as_bytes());
    assert_eq!(op1.section.id.as_deref(), Some("IDLE-TIMEOUT"));
    assert_eq!(op1.section.sections.len(), 2);
    assert_eq!(
        model.payload_of("op-3").unwrap().section.id.as_deref(),
        Some("REMEMBER-ME")
    );
    assert_eq!(model.delta_text.as_deref(), Some(DELTA));
    let expected = ChangeDelta::parse_str(DELTA, &model.manifest)
        .unwrap()
        .identity(
            &model.manifest,
            &[
                DeltaPayload {
                    path: "payload/op-1.xml",
                    bytes: PAYLOAD_OP1.as_bytes(),
                },
                DeltaPayload {
                    path: "payload/op-3.xml",
                    bytes: PAYLOAD_OP3.as_bytes(),
                },
            ],
        )
        .unwrap();
    assert_eq!(model.delta_identity, expected.digest());
    fs::write(
        directory(&root).join(&op1.path),
        PAYLOAD_OP1.replace("15 minutes", "16 minutes"),
    )
    .unwrap();
    assert_ne!(model.delta_identity, read(&root).unwrap().delta_identity);
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-PAYLOAD")]
fn model_without_delta_has_no_operations() {
    let model = read(&fixture(None)).unwrap();
    assert!(model.operations.is_empty());
    assert!(model.payload.is_empty());
    assert!(model.diagnostics.is_empty());
    assert_eq!(model.delta_text, None);
    assert_eq!(
        model.delta_identity,
        ChangeDelta::default()
            .identity(&model.manifest, &[])
            .unwrap()
            .digest()
    );
}

fn refusal(r: Result<ChangeModel, ModelError>) -> (DeltaErrorKind, String, &'static str) {
    match r {
        Err(ModelError::Delta(e)) => (e.kind, e.operation, e.reason),
        other => panic!("expected delta refusal, got {other:?}"),
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-READ-REFUSALS")]
fn model_refuses_broken_payload_files() {
    let root = fixture(Some(DELTA));
    fs::remove_file(directory(&root).join("payload/op-3.xml")).unwrap();
    assert_eq!(
        refusal(read(&root)),
        (
            DeltaErrorKind::Payload,
            "op-3".into(),
            "payload file is missing or unreadable"
        )
    );
    for (bytes, reason) in [
        (
            PAYLOAD_OP1
                .replace(
                    "</spec>\n",
                    "  <EXTRA title=\"Extra\">\n  </EXTRA>\n</spec>\n",
                )
                .into_bytes(),
            "payload file must hold exactly one top-level section and nothing else but a title",
        ),
        (
            PAYLOAD_OP1
                .replace("IDLE-TIMEOUT", "OTHER-UNIT")
                .into_bytes(),
            "payload section id differs from the target id",
        ),
        (vec![0xff], "payload file is not UTF-8"),
        (
            b"<spec".to_vec(),
            "payload file is not a native XML spec document",
        ),
    ] {
        let root = fixture(Some(DELTA));
        fs::write(directory(&root).join("payload/op-1.xml"), bytes).unwrap();
        assert_eq!(
            refusal(read(&root)),
            (DeltaErrorKind::Payload, "op-1".into(), reason)
        );
    }
    let root = fixture(Some(
        "schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"retext\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#IDLE-TIMEOUT\"\npayload = \"payload/op-1.xml\"\n",
    ));
    assert_eq!(
        refusal(read(&root)),
        (
            DeltaErrorKind::Payload,
            "op-1".into(),
            "a retext payload has no child section"
        )
    );
    assert_eq!(
        refusal(read(&fixture(Some("schema = 1\n[[operation]\n")))).0,
        DeltaErrorKind::Syntax
    );
}

const ID: &str = "chg-0123456789abcdef0123456789abcdef";
const TEXT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../formats/corpora/change-manifest/e1/valid/representative.toml"
));
const DELTA: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../formats/corpora/change-delta/e1/valid/representative.toml"
));
const PAYLOAD_OP1: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<spec xmlns="https://vibevm.org/spec/1">
  <IDLE-TIMEOUT title="Idle timeout" kind="req" key="Idle timeout">
    <p>The system SHALL end a session after 15 minutes without activity.</p>
    <ACTIVE-SESSION-IS-KEPT title="Active session is kept" kind="scenario" key="Active session is kept">
      <p>WHEN a request arrives within 15 minutes THEN the session stays open.</p>
    </ACTIVE-SESSION-IS-KEPT>
    <SESSION-ENDS-WHEN-IDLE title="Session ends when idle" kind="scenario" key="Session ends when idle">
      <p>WHEN no request arrives for 15 minutes THEN the session ends.</p>
    </SESSION-ENDS-WHEN-IDLE>
  </IDLE-TIMEOUT>
</spec>
"#;
const PAYLOAD_OP3: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<spec xmlns="https://vibevm.org/spec/1">
  <title>Payload of op-3</title>
  <REMEMBER-ME title="Remember me" kind="req" key="Remember me">
    <p>The system SHALL keep a remembered session for 30 days.</p>
  </REMEMBER-ME>
</spec>
"#;
