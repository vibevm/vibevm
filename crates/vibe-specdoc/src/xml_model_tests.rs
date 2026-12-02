//! Reader and writer tests of the PROP-078 section attributes.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#SECTION-ATTRIBUTES-XML");

use crate::doc::{Cond, CondOs, Section, SpecDoc, UnitKind, Vocabulary};
use crate::{from_xml, from_xml_with, to_xml};

const ROUND_TRIP: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title id=\"session\">Session</title>\n",
    "  <Idle_timeout title=\"Idle timeout\" kind=\"req\" key=\"Idle timeout\">\n",
    "    <p>The system SHALL end a session after 15 minutes without activity.</p>\n",
    "    <Idle_timeout-s-Active_session_is_kept title=\"Active session is kept\" kind=\"scenario\" key=\"Active session is kept\">\n",
    "      <p>WHEN a request arrives within 15 minutes THEN the session stays open.</p>\n",
    "    </Idle_timeout-s-Active_session_is_kept>\n",
    "  </Idle_timeout>\n",
    "  <section id=\"2-retention\" title=\"Retention\" kind=\"principle\" label=\"speckit:principle\">\n",
    "    <p>Sessions are never kept longer than needed.</p>\n",
    "  </section>\n",
    "</spec>\n",
);

const DOC_VOCABULARY: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <Install title=\"Install\" kind=\"guide\" when=\"os:linux\">\n",
    "    <p>Run the installer.</p>\n",
    "  </Install>\n",
    "</spec>\n",
);

const PLAIN: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <three-bands title=\"Three\">\n",
    "    <p>body</p>\n",
    "  </three-bands>\n",
    "</spec>\n",
);

#[test]
fn kind_key_and_label_round_trip_byte_for_byte() {
    let doc = from_xml(ROUND_TRIP).unwrap();
    let req = &doc.sections[0];
    assert_eq!(req.kind, Some(UnitKind::Req));
    assert_eq!(req.key.as_deref(), Some("Idle timeout"));
    assert!(req.label.is_empty());
    let scenario = &req.sections[0];
    assert_eq!(scenario.kind, Some(UnitKind::Scenario));
    assert_eq!(scenario.key.as_deref(), Some("Active session is kept"));
    let principle = &doc.sections[1];
    assert_eq!(principle.id.as_deref(), Some("2-retention"));
    assert_eq!(principle.kind, Some(UnitKind::Principle));
    assert_eq!(principle.key, None);
    assert_eq!(principle.label, ["speckit:principle"]);
    assert_eq!(to_xml(&doc), ROUND_TRIP);
}

#[test]
fn the_writer_orders_title_kind_key_label_then_when() {
    let a = Section {
        id: Some("R".into()),
        title: "R".into(),
        kind: Some(UnitKind::Req),
        key: Some("K".into()),
        label: vec!["a:b".into()],
        when: Some(Cond::Os(CondOs::Linux)),
        ..Default::default()
    };
    let b = Section {
        id: Some("1-r".into()),
        title: "T".into(),
        kind: Some(UnitKind::Design),
        ..Default::default()
    };
    let xml = to_xml(&SpecDoc {
        sections: vec![a, b],
        ..Default::default()
    });
    assert!(xml.contains(r#"<R title="R" kind="req" key="K" label="a:b" when="os:linux">"#));
    assert!(xml.contains(r#"<section id="1-r" title="T" kind="design">"#));
}

#[test]
fn specdoc5_xml_label_vectors() {
    let mut digests = Vec::new();
    for (element, labels) in [
        (r#"<R title="R"/>"#, &[][..]),
        (r#"<R title="R" label="a:b"/>"#, &["a:b"][..]),
        (r#"<R title="R" label="a:b c:d"/>"#, &["a:b", "c:d"][..]),
        (r#"<R title="R" label="a:b a:b"/>"#, &["a:b", "a:b"][..]),
    ] {
        let doc = from_xml(&one(element)).unwrap();
        let section = &doc.sections[0];
        assert_eq!(section.label, labels);
        let xml = to_xml(&doc);
        assert_eq!(
            xml.matches(" label=").count(),
            usize::from(!labels.is_empty())
        );
        assert!(xml.contains(&element.replace("/>", ">")));
        assert_eq!(from_xml(&xml).unwrap(), doc);
        digests.push(crate::unit_digest(section));
    }
    assert_eq!(
        digests[0],
        "sha256:82786275a582e32e92bdc6c110d8220f2b9007655eb84d2a70118c9bb524eb27"
    );
    assert_eq!(
        digests[1],
        "sha256:0fea43e7c2430f6b455fc403e6dddc04bf508c85238606f88f424935e45773b5"
    );
    assert_ne!(digests[1], digests[3]);
    let reversed = from_xml(&one(r#"<R title="R" label="c:d a:b"/>"#)).unwrap();
    assert_ne!(digests[2], crate::unit_digest(&reversed.sections[0]));

    for tag in ["R", r#"section id="1-r""#] {
        let attrs = r#"title="R" kind="req" key="K" label="a:b a:b" when="os:linux""#;
        let input = format!("<{tag} {attrs}/>").replace("a:b a:b", "a:b   a:b");
        let doc = from_xml_with(&one(&input), Vocabulary::Doc).unwrap();
        let xml = to_xml(&doc);
        assert!(xml.contains(&format!("<{tag} {attrs}>")));
        assert_eq!(from_xml_with(&xml, Vocabulary::Doc).unwrap(), doc);
    }
}

#[test]
fn every_kind_has_one_wire_spelling() {
    for (kind, wire) in [
        (UnitKind::Req, "req"),
        (UnitKind::Scenario, "scenario"),
        (UnitKind::Principle, "principle"),
        (UnitKind::Prop, "prop"),
        (UnitKind::Design, "design"),
        (UnitKind::Guide, "guide"),
    ] {
        assert_eq!(kind.as_str(), wire);
        assert_eq!(UnitKind::parse(wire), Some(kind));
    }
    assert_eq!(UnitKind::ALL.len(), 6);
    assert_eq!(UnitKind::parse("Req"), None);
}

fn assert_refusal(section: &str, prefix: &str) {
    let err = from_xml(&one(section)).unwrap_err();
    assert_eq!(err.line, 2);
    assert!(err.message.starts_with(prefix), "{}", err.message);
}

#[test]
fn an_unknown_kind_is_refused() {
    assert_refusal(
        r#"<R title="R" kind="requirement"/>"#,
        "the `kind` attribute of <R> has the unknown value `requirement` — the kinds are req, scenario, principle, prop, design, guide",
    );
}

#[test]
fn a_bad_key_is_refused() {
    for value in ["", " lead", "trail ", "tab&#x9;inside"] {
        assert_refusal(
            &format!(r#"<R title="R" key="{value}"/>"#),
            "the `key` attribute of <R> must be non-empty text without control characters and without surrounding whitespace",
        );
    }
}

#[test]
fn a_bad_label_is_refused() {
    for value in [
        "",
        " a:b",
        "a:b ",
        "SpecKit:story",
        "speckit",
        "speckit:",
        ":story",
        "speckit:user story",
        "a:b:c",
    ] {
        assert_refusal(
            &format!(r#"<R title="R" label="{value}"/>"#),
            &format!(
                "the `label` attribute of <R> must look like `dialect:word` in lowercase, got `{value}`"
            ),
        );
    }
    for value in ["speckit:user-story", "openspec:purpose"] {
        from_xml(&one(&format!(r#"<R title="R" label="{value}"/>"#))).unwrap();
    }
}

#[test]
fn a_section_without_an_id_cannot_carry_model_attributes() {
    for (attribute, name) in [
        (r#"kind="req""#, "kind"),
        (r#"key="K""#, "key"),
        (r#"label="a:b""#, "label"),
    ] {
        assert_refusal(
            &format!(r#"<section title="T" {attribute}/>"#),
            &format!(
                "a <section> without an `id` cannot carry `{name}` — only a section with an id is a unit"
            ),
        );
    }
}

#[test]
fn the_documentation_vocabulary_reads_them_too() {
    let doc = from_xml_with(DOC_VOCABULARY, Vocabulary::Doc).unwrap();
    assert_eq!(doc.sections[0].kind, Some(UnitKind::Guide));
    assert_eq!(doc.sections[0].when, Some(Cond::Os(CondOs::Linux)));
    assert_eq!(to_xml(&doc), DOC_VOCABULARY);
}

#[test]
fn other_elements_still_refuse_the_attributes() {
    for (element, expected) in [
        (
            r#"<p kind="req">x</p>"#,
            "the <p> element has no `kind` attribute",
        ),
        (
            r#"<title id="t" key="K">T</title>"#,
            "the <title> element has no `key` attribute",
        ),
    ] {
        let error = from_xml(&one(element)).unwrap_err();
        assert!(error.message.contains(expected), "{}", error.message);
    }
}

#[test]
fn a_document_without_model_attributes_reads_none() {
    let doc = from_xml(PLAIN).unwrap();
    let section = &doc.sections[0];
    assert_eq!(section.kind, None);
    assert_eq!(section.key, None);
    assert!(section.label.is_empty());
    assert!(section.relations.is_empty());
    assert_eq!(to_xml(&doc), PLAIN);
}

/// A one-section document whose section element is `element`.
fn one(element: &str) -> String {
    format!("<spec xmlns=\"https://vibevm.org/spec/1\">\n  {element}\n</spec>\n")
}
