//! Whether a document uses the unit model, and the Markdown refusal (PROP-078 ##MARKDOWN-FORM-UNSUPPORTED).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#MARKDOWN-FORM-UNSUPPORTED");

use crate::doc::{Relation, RelationVerb, Section, SpecDoc, UnitKind, Vocabulary};
use crate::{
    Conversion, Direction, MARKDOWN_HAS_NO_UNIT_MODEL, UNSUPPORTED_TARGET_FORMAT, convert,
    convert_with, from_markdown, has_model_attributes, to_xml,
};

fn plain_leaf() -> Section {
    Section {
        id: Some("C".into()),
        title: "C".into(),
        ..Default::default()
    }
}

#[test]
fn a_plain_document_has_no_model_attributes() {
    assert!(!has_model_attributes(&SpecDoc::default()));
    assert!(!has_model_attributes(&nested(plain_leaf())));
}

#[test]
fn a_kind_key_label_or_relation_at_any_depth_is_seen() {
    for leaf in [
        Section {
            kind: Some(UnitKind::Scenario),
            ..plain_leaf()
        },
        Section {
            key: Some("C key".into()),
            ..plain_leaf()
        },
        Section {
            label: vec!["openspec:purpose".into()],
            ..plain_leaf()
        },
        Section {
            relations: vec![Relation {
                verb: RelationVerb::Refines,
                target: "spec://org.acme/auth/common/SESSION#IDLE".into(),
            }],
            ..plain_leaf()
        },
    ] {
        assert!(has_model_attributes(&nested(leaf)));
    }
}

#[test]
fn conversion_to_markdown_refuses_a_document_with_model_attributes() {
    let plain = plain_xml();
    let kinded = plain.replace("<R title=\"R\">", "<R title=\"R\" kind=\"req\">");
    assert_ne!(kinded, plain);
    for verdict in [
        convert(&kinded, Direction::ToMarkdown),
        convert_with(&kinded, Direction::ToMarkdown, Vocabulary::Doc),
    ] {
        let Conversion::IrDivergent { detail } = verdict.unwrap() else {
            panic!("expected a Markdown refusal")
        };
        assert!(detail.starts_with("unsupported-target-format:"));
        assert_eq!(
            detail,
            format!("{UNSUPPORTED_TARGET_FORMAT}: {MARKDOWN_HAS_NO_UNIT_MODEL}")
        );
    }
}

#[test]
fn the_same_document_without_them_converts_byte_stable() {
    assert!(matches!(
        convert(&plain_xml(), Direction::ToMarkdown).unwrap(),
        Conversion::ByteStable { .. }
    ));
}

/// `leaf` as the grandchild of two plain sections `A` and `B`.
fn nested(leaf: Section) -> SpecDoc {
    let b = Section {
        id: Some("B".into()),
        title: "B".into(),
        sections: vec![leaf],
        ..Default::default()
    };
    let a = Section {
        id: Some("A".into()),
        title: "A".into(),
        sections: vec![b],
        ..Default::default()
    };
    SpecDoc {
        sections: vec![a],
        ..Default::default()
    }
}

/// The canonical XML of a titled document with one plain section `R`.
fn plain_xml() -> String {
    to_xml(&from_markdown("# T {#t}\n\n## R {#R}\n\nbody\n").expect("parses"))
}
