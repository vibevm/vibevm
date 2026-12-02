//! Reader and writer tests of the PROP-078 relates element.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#RELATES-ELEMENT-XML");

use crate::doc::{Relation, RelationVerb};
use crate::{
    CONVERTER_RECIPE, SourceKind, from_markdown, from_xml, project_spec_text, to_markdown, to_xml,
    unit_digest,
};
use std::path::Path;

const WITH_MODEL: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title id=\"remember-me\">Remember me</title>\n",
    "  <FR-003 title=\"FR-003\" kind=\"req\" key=\"FR-003\" label=\"speckit:functional-requirement\">\n",
    "    <status stage=\"spec\" state=\"done\"/>\n",
    "    <relates verb=\"refines\" ref=\"spec://org.acme/session-policy/openspec/session#Idle_timeout\"/>\n",
    "    <relates verb=\"references\" ref=\"spec://org.acme/auth/common/SESSION#IDLE\"/>\n",
    "    <relates verb=\"refines\" ref=\"spec://org.acme/session-policy/openspec/session#Idle_timeout\"/>\n",
    "    <p>System MUST keep a remembered session for at most 30 days.</p>\n",
    "    <p><RETENTION fact=\"true\" status=\"impl/done\">Remembered sessions expire.</RETENTION></p>\n",
    "  </FR-003>\n",
    "</spec>\n",
);

const WITHOUT_MODEL: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title id=\"remember-me\">Remember me</title>\n",
    "  <FR-003 title=\"FR-003\">\n",
    "    <status stage=\"spec\" state=\"done\"/>\n",
    "    <p>System MUST keep a remembered session for at most 30 days.</p>\n",
    "    <p><RETENTION fact=\"true\" status=\"impl/done\">Remembered sessions expire.</RETENTION></p>\n",
    "  </FR-003>\n",
    "</spec>\n",
);

#[test]
fn relations_round_trip_in_written_order_with_duplicates() {
    let doc = from_xml(WITH_MODEL).unwrap();
    let first = Relation {
        verb: RelationVerb::Refines,
        target: "spec://org.acme/session-policy/openspec/session#Idle_timeout".into(),
    };
    let other = Relation {
        verb: RelationVerb::References,
        target: "spec://org.acme/auth/common/SESSION#IDLE".into(),
    };
    let unit = &doc.sections[0];
    assert_eq!(unit.relations, [first.clone(), other, first]);
    assert!(unit.status.is_some());
    assert_eq!(unit.blocks.len(), 2);
    assert_eq!(to_xml(&doc), WITH_MODEL);
}

#[test]
fn every_verb_has_one_wire_spelling() {
    for (verb, wire) in [
        (RelationVerb::References, "references"),
        (RelationVerb::Refines, "refines"),
        (RelationVerb::Supersedes, "supersedes"),
        (RelationVerb::Serves, "serves"),
    ] {
        assert_eq!(verb.as_str(), wire);
        assert_eq!(RelationVerb::parse(wire), Some(verb));
    }
    assert_eq!(RelationVerb::parse("implements"), None);
}

const REL: &str = r#"<relates verb="refines" ref="spec://a/b/c#d"/>"#;

fn assert_refusal(xml: &str, message: &str) {
    let err = from_xml(xml).unwrap_err();
    assert!(err.message.starts_with(message), "{}", err.message);
    assert!(err.line > 0);
}

#[test]
fn relates_after_a_block_or_child_section_is_refused() {
    for child in ["<p>x</p>", r#"<S title="S"/>"#] {
        assert_refusal(
            &in_section(&format!("{child}\n    {REL}")),
            "a <relates> element must come before the blocks and child sections of its section",
        );
    }
    assert_refusal(
        &in_section(&format!(
            "{REL}\n    <status stage=\"spec\" state=\"done\"/>"
        )),
        "a section <status> must be the section's first child",
    );
}

#[test]
fn an_unknown_verb_is_refused() {
    assert_refusal(
        &in_section(&REL.replace("refines", "implements")),
        "the `verb` attribute of <relates> has the unknown value `implements` — the verbs are references, refines, supersedes, serves",
    );
}

#[test]
fn a_ref_without_scheme_or_anchor_is_refused() {
    for value in [
        "org.acme/auth/common/SESSION#IDLE",
        "spec://org.acme/auth/common/SESSION",
        "spec://org.acme/auth/common/SESSION#",
    ] {
        assert_refusal(
            &in_section(&REL.replace("spec://a/b/c#d", value)),
            &format!(
                "the `ref` attribute of <relates> must be a spec:// address with an anchor, got `{value}`"
            ),
        );
    }
}

#[test]
fn relates_has_no_content_and_exactly_two_attributes() {
    let paired = |body: &str| in_section(&REL.replace("/>", &format!(">{body}</relates>")));
    for body in ["text", " ", "<p/>"] {
        assert_refusal(&paired(body), "a <relates> element has no content");
    }
    assert_eq!(
        from_xml(&paired("")).unwrap().sections[0].relations.len(),
        1
    );
    for (element, message) in [
        (
            r#"<relates ref="spec://a/b/c#d"/>"#,
            "the <relates> element requires a `verb` attribute",
        ),
        (
            r#"<relates verb="refines"/>"#,
            "the <relates> element requires a `ref` attribute",
        ),
        (
            r#"<relates verb="refines" ref="spec://a/b/c#d" note="x"/>"#,
            "the <relates> element has no `note` attribute",
        ),
    ] {
        assert_refusal(&in_section(element), message);
    }
}

#[test]
fn a_section_without_an_id_cannot_carry_relates() {
    assert_refusal(
        &format!(
            r#"<spec xmlns="https://vibevm.org/spec/1"><section title="T">{REL}</section></spec>"#
        ),
        "a <section> without an `id` cannot carry `relates` — only a section with an id is a unit",
    );
    assert_refusal(
        &format!(r#"<spec xmlns="https://vibevm.org/spec/1">{REL}</spec>"#),
        "the dialect has no <relates> element (inside <spec>) — the vocabulary is closed",
    );
}

#[test]
fn a_named_section_called_relates_still_reads() {
    let doc = from_xml(r#"<spec xmlns="https://vibevm.org/spec/1"><relates title="Relates"><p>x</p></relates></spec>"#).unwrap();
    let [section] = doc.sections.as_slice() else {
        panic!("expected one named section")
    };
    assert_eq!(section.id.as_deref(), Some("relates"));
    assert_eq!(section.title, "Relates");
    assert!(section.relations.is_empty());
}

#[test]
fn the_projection_preserves_the_unit_model() {
    let (md, kind) = project_spec_text(Path::new("D.xml"), WITH_MODEL).unwrap();
    assert_eq!(kind, SourceKind::XmlProjected);
    assert_eq!(md, to_markdown(&from_xml(WITH_MODEL).unwrap()));
    assert!(md.lines().any(|line| line
        == r#"## FR-003 {#FR-003 kind=req key="FR-003" label="speckit:functional-requirement"}"#));
    assert!(md.contains("RETENTION"));
    assert_eq!(from_markdown(&md).unwrap(), from_xml(WITH_MODEL).unwrap());
}

#[test]
fn specdoc5_ordered_relation_lines() {
    let md = concat!(
        "## Rule {#R kind=req}\n@status:spec/done\n",
        "@relates:serves spec://org.demo/p/D#A\n",
        "@relates:refines spec://org.demo/p/D#B\n",
        "@relates:serves spec://org.demo/p/D#A\n\nBody.\n\n"
    );
    let xml = r#"<spec xmlns="https://vibevm.org/spec/1"><R title="Rule" kind="req">
        <status stage="spec" state="done"/>
        <relates verb="serves" ref="spec://org.demo/p/D#A"/>
        <relates verb="refines" ref="spec://org.demo/p/D#B"/>
        <relates verb="serves" ref="spec://org.demo/p/D#A"/>
        <p>Body.</p></R></spec>"#;
    let doc = from_markdown(md).unwrap();
    let other = from_xml(xml).unwrap();
    let unit = &doc.sections[0];
    assert_eq!(doc, other);
    assert_eq!(unit_digest(unit), unit_digest(&other.sections[0]));
    assert_eq!(to_markdown(&doc), md);
    assert_eq!(unit.blocks.len(), 1);
    assert_eq!(
        unit.relations
            .iter()
            .map(|r| (r.verb.as_str(), r.target.as_str()))
            .collect::<Vec<_>>(),
        [
            ("serves", "spec://org.demo/p/D#A"),
            ("refines", "spec://org.demo/p/D#B"),
            ("serves", "spec://org.demo/p/D#A")
        ]
    );
}

#[test]
fn specdoc5_ordered_relation_lines_ownership() {
    let md = concat!(
        "## Parent {#P}\n\n```\n@relates:bogus\n```\n\n",
        "### Child {#C}\n@relates:references spec://a/b#c\n@relates:supersedes spec://a/b#d\n\n"
    );
    let doc = from_markdown(md).unwrap();
    let parent = &doc.sections[0];
    assert!(parent.relations.is_empty());
    assert_eq!(parent.sections[0].relations.len(), 2);
    assert!(parent.sections[0].blocks.is_empty());
    assert_eq!(to_markdown(&doc), md);
    let rel = "@relates:serves spec://a/b#c";
    for (heading, n) in [("", 1), ("# Title {#T}\n", 2), ("## Anonymous\n", 2)] {
        let err = from_markdown(&format!("{heading}{rel}")).unwrap_err();
        assert_eq!(
            (err.line, err.message.as_str()),
            (n, "a relation requires a section with an id")
        );
    }
}

#[test]
fn specdoc5_ordered_relation_lines_errors() {
    for (body, n, msg) in [
        (
            "@relates:links spec://a/b#c",
            2,
            "unknown relation verb `links`",
        ),
        (
            "@relates:refines spec://org.demo/p/D#",
            2,
            "a relation target must be a spec:// address with an anchor, got `spec://org.demo/p/D#`",
        ),
        (
            "@relates:serves",
            2,
            "a relation line requires a verb and one target",
        ),
        (
            "@relates:serves spec://a/b#c extra",
            2,
            "a relation line requires a verb and one target",
        ),
        (
            "@relates:refines spec://a/b#c\n@status:spec/done",
            3,
            "the status line of `R` must come before its relations",
        ),
        (
            "@status:spec/work\n@relates:serves spec://a/b#c\n@status:spec/done",
            4,
            "the unit `R` has more than one status line",
        ),
        (
            "Body.\n@relates:serves spec://a/b#c",
            3,
            "a `@relates:` line of `R` must come before the blocks and child sections of its section",
        ),
    ] {
        let err = from_markdown(&format!("## Rule {{#R}}\n{body}")).unwrap_err();
        assert_eq!((err.line, err.message.as_str()), (n, msg));
    }
}

#[test]
fn a_document_without_the_model_is_unchanged() {
    let doc = from_xml(WITHOUT_MODEL).unwrap();
    assert!(
        doc.sections
            .iter()
            .all(|section| section.relations.is_empty())
    );
    assert_eq!(to_xml(&doc), WITHOUT_MODEL);
    assert_eq!(CONVERTER_RECIPE, "specdoc/5");
}

/// A document whose only top-level section is `R` with `body` inside.
fn in_section(body: &str) -> String {
    format!(
        "<spec xmlns=\"https://vibevm.org/spec/1\">\n  <R title=\"R\">\n    {body}\n  </R>\n</spec>\n"
    )
}
