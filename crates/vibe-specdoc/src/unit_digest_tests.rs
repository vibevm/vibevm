//! The unit digest and its test vectors (PROP-078 ##UNIT-DIGEST).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-DIGEST");

use crate::doc::{Block, RelationVerb, Section, StatusEl, UnitKind};
use crate::{from_xml, unit_digest};
use progress_core::model::{Stage, State};

const DOCUMENT: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <Idle_timeout title=\"Idle timeout\" kind=\"req\" key=\"Idle timeout\">\n",
    "    <relates verb=\"refines\" ref=\"spec://org.acme/policy/common/SESSION#IDLE-LIMIT\"/>\n",
    "    <p>The system SHALL end a session after 15 minutes without activity.</p>\n",
    "    <Idle_timeout-s-Active_session_is_kept title=\"Active session is kept\" kind=\"scenario\" key=\"Active session is kept\">\n",
    "      <p>WHEN a request arrives within 15 minutes THEN the session stays open.</p>\n",
    "    </Idle_timeout-s-Active_session_is_kept>\n",
    "  </Idle_timeout>\n",
    "</spec>\n",
);

const CHILD_ALONE: &str = concat!(
    "<Idle_timeout-s-Active_session_is_kept title=\"Active session is kept\" kind=\"scenario\" key=\"Active session is kept\">\n",
    "  <p>WHEN a request arrives within 15 minutes THEN the session stays open.</p>\n",
    "</Idle_timeout-s-Active_session_is_kept>",
);

const SECTION_DIGEST: &str =
    "sha256:0cb2b712480652dab6810b9f50ab0722ef665407d5f3b8f09b4eb345bd435349";
const CHILD_DIGEST: &str =
    "sha256:dc35c8e8a54410a4bc973d84b09ad210efa81c721385a5ad329a4d77aa9ade95";

fn requirement() -> Section {
    from_xml(DOCUMENT).expect("parses").sections.remove(0)
}

#[test]
fn the_digest_matches_the_test_vectors() {
    let section = requirement();
    let child = &section.sections[0];
    assert_eq!(crate::xml_out::section_bytes(child), CHILD_ALONE.as_bytes());
    let digest = unit_digest(&section);
    assert_eq!(digest, SECTION_DIGEST);
    assert_eq!(unit_digest(child), CHILD_DIGEST);
    let hex = digest.strip_prefix("sha256:").unwrap();
    assert_eq!(hex.len(), 64);
    assert!(
        hex.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    );
}

#[test]
fn equal_sections_give_equal_digests() {
    let section = requirement();
    assert_eq!(unit_digest(&section), unit_digest(&section.clone()));
}

#[test]
fn the_digest_changes_with_every_part() {
    fn changes(part: &str, edit: impl FnOnce(&mut Section)) {
        let mut section = requirement();
        edit(&mut section);
        assert_ne!(
            unit_digest(&section),
            SECTION_DIGEST,
            "editing {part} did not change the digest"
        );
    }
    changes("id", |s| s.id = Some("Other".into()));
    changes("title", |s| s.title = "Other".into());
    changes("kind", |s| s.kind = Some(UnitKind::Principle));
    changes("key", |s| s.key = Some("Other".into()));
    changes("label", |s| s.label = Some("openspec:requirement".into()));
    changes("status", |s| {
        s.status = Some(StatusEl {
            stage: Stage::Spec,
            state: State::Done,
            action: None,
            actionstage: None,
            audience: Vec::new(),
            comment: None,
            r#ref: None,
        })
    });
    changes("relation", |s| s.relations[0].verb = RelationVerb::Serves);
    changes("block", |s| {
        let Block::Paragraph(unit) = &mut s.blocks[0].block else {
            panic!("expected a paragraph")
        };
        unit.text.push('!');
    });
    changes("child", |s| s.sections[0].key = Some("Other".into()));
}
