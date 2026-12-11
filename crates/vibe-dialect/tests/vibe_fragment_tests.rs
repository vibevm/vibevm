specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#UNIFIED-SPECDOC-IN-DIALECTS");

use vibe_dialect::{
    Severity, UnitOrigin,
    blocks::lower_blocks_with_origins,
    vibe_ledger::{mark_authored_section, validate_document_namespace},
};
use vibe_specdoc::{
    doc::{Block, BlockNode, Section, SpecDoc, Unit},
    from_xml, to_xml,
};

#[test]
fn vanilla_blocks_and_decoys_remain_byte_identical() {
    let input =
        "`@fact:X` @alice @param me@example.org @fission-ai/openspec see ##ID {\"k\":\"{#v}\"}";
    let result = lower_blocks_with_origins(input, "f", 100);
    assert!(result.fact_origins.is_empty() && result.diagnostics.is_empty());
    assert_eq!(
        result.blocks,
        [BlockNode::plain(Block::Paragraph(Unit {
            fact: None,
            text: input.into()
        }))]
    );
    let input = "    @fact:X\n\n## Heading\n\n<div>@fact:X</div>\n\n---\n\n```\n@fact:X\n```";
    let result = lower_blocks_with_origins(input, "f", 55);
    assert!(result.fact_origins.is_empty());
    assert_eq!(result.diagnostics.len(), 4);
    assert!(
        result
            .diagnostics
            .iter()
            .all(|d| d.code == "opaque-block" && d.severity == Severity::Info)
    );
}

#[test]
fn rich_paragraph_list_task_table_quote_and_code_facts_lower_and_roundtrip_xml() {
    let md = "##P prose\ncontinued @impl/done\n\n- [ ] @fact:A unchecked\n- [x] @fact:B checked\n- [X] @fact:C capital\n\n| key | value |\n|---|---|\n| @fact:D cell | @fact:E body @requires:verification @test/done |\n\n> @fact:Q quoted\n\n@fact/code:F example\n\n```rs\n@fact:NOT_A_FACT\n```";
    let r = lower_blocks_with_origins(md, "file.md", 7);
    assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
    assert_eq!(
        r.fact_origins
            .iter()
            .map(|o| (o.id.as_str(), o.start_line, o.end_line))
            .collect::<Vec<_>>(),
        [
            ("P", 7, 8),
            ("A", 10, 10),
            ("B", 11, 11),
            ("C", 12, 12),
            ("D", 16, 16),
            ("E", 16, 16),
            ("Q", 18, 18),
            ("F", 20, 24)
        ]
    );
    assert!(
        matches!(&r.blocks[0].block,Block::Paragraph(u) if u.text=="prose\ncontinued" && u.fact.as_ref().is_some_and(|f| f.status.is_some()))
    );
    assert!(
        matches!(&r.blocks[1].block,Block::List{items,..} if items.iter().map(|u|u.text.as_str()).collect::<Vec<_>>()==["[ ] unchecked","[x] checked","[X] capital"])
    );
    assert!(
        matches!(&r.blocks[2].block,Block::Table{rows} if rows[1][1].text=="body" && rows[1][1].fact.as_ref().is_some_and(|f| f.requirements.is_some()))
    );
    assert!(matches!(&r.blocks[3].block,Block::Quote(u) if u.text=="quoted"));
    assert!(
        matches!(&r.blocks[5].block,Block::Fence{lang,text,fact} if lang.as_deref()==Some("rs") && text=="@fact:NOT_A_FACT" && fact.as_deref()==Some("F"))
    );
    let doc = SpecDoc {
        preamble: r.blocks,
        ..Default::default()
    };
    assert_eq!(from_xml(&to_xml(&doc)), Ok(doc));
}

#[test]
fn malformed_vibe_directives_emit_closed_codes_with_physical_lines() {
    for (md, code, at) in [
        ("- ok\n- @fact:9BAD fail", "invalid-key", 9),
        ("@fact/code:C no fence", "unsupported-construct", 8),
        ("@fact:A body @status:bogus", "unsupported-construct", 8),
        ("@fact:A body @requires:", "unsupported-construct", 8),
        ("- ##A first\n- ##A later", "duplicate-key", 9),
    ] {
        let r = lower_blocks_with_origins(md, "f", 8);
        assert!(r.fact_origins.is_empty());
        assert!(
            matches!(&r.blocks[..],[b] if matches!(&b.block,Block::Fence{lang,text,fact} if lang.as_deref()==Some("text") && text==md && fact.is_none()))
        );
        assert!(!r.diagnostics.is_empty());
        for d in r.diagnostics {
            assert_eq!(
                (d.severity, d.code, d.start_line, d.end_line),
                (Severity::Error, code, Some(at), Some(at)),
                "{md}: {}",
                d.message
            );
            assert!(d.address.is_none() && d.fix.is_none());
        }
    }
}

fn origin(id: &str, line: u32) -> UnitOrigin {
    UnitOrigin {
        id: id.into(),
        start_line: line,
        end_line: line,
        attrs: Default::default(),
    }
}
fn section(id: &str) -> Section {
    Section {
        id: Some(id.into()),
        title: "Same title".into(),
        ..Default::default()
    }
}

#[test]
fn document_id_ledger_structural_precedence_both_orders_and_duplicate_code_facts() {
    for structural_first in [true, false] {
        let md = "@fact/code:DUP one\n```rs\n1\n```\n\n@fact/code:DUP two\n```rs\n2\n```\n\n##FR-001 prose";
        let mut r = lower_blocks_with_origins(md, "f", 10);
        let mut doc = SpecDoc {
            preamble: r.blocks,
            sections: vec![section("FR-001"), section("FR-001"), section("CUSTOM")],
            ..Default::default()
        };
        let custom = usize::from(structural_first);
        let mut units = vec![
            origin("FR-001", 2),
            origin("FR-001", 40),
            origin("CUSTOM", 60),
        ];
        mark_authored_section(&mut units[custom]);
        mark_authored_section(&mut units[2]);
        let mut ds = Vec::new();
        validate_document_namespace(
            &mut doc,
            "f",
            None,
            &["FR-001".to_owned()].into(),
            &mut units,
            &mut r.fact_origins,
            &mut ds,
        );
        assert_eq!(
            units,
            [
                origin("FR-001", if structural_first { 2 } else { 40 }),
                origin("CUSTOM", 60)
            ]
        );
        assert_eq!(doc.sections[custom].id, None);
        assert_eq!(doc.sections[1 - custom].id.as_deref(), Some("FR-001"));
        assert!(
            matches!(&doc.preamble[1].block,Block::Fence{fact,..} if fact.as_deref()==Some("DUP"))
        );
        assert!(matches!(&doc.preamble[3].block,Block::Fence{fact,..} if fact.is_none()));
        assert_eq!(
            r.fact_origins
                .iter()
                .map(|o| (&*o.id, o.start_line, o.end_line))
                .collect::<Vec<_>>(),
            [("DUP", 10, 13)]
        );
        assert_eq!(ds.len(), 3);
        assert!(ds.iter().all(|d| d.code == "duplicate-key"));
        assert!(ds.iter().any(|d| d.start_line == Some(15)
            && d.end_line == Some(18)
            && d.message.contains("line 10")));
        assert_eq!(from_xml(&to_xml(&doc)), Ok(doc));
    }
}

#[test]
fn authored_section_and_fact_compare_source_lines_not_pivot_order() {
    for earlier in [true, false] {
        let mut r = lower_blocks_with_origins("##X body", "f", 12);
        let mut doc = SpecDoc {
            preamble: r.blocks,
            sections: vec![section("X")],
            ..Default::default()
        };
        let mut units = vec![origin("X", if earlier { 5 } else { 15 })];
        mark_authored_section(&mut units[0]);
        let mut ds = Vec::new();
        validate_document_namespace(
            &mut doc,
            "f",
            None,
            &Default::default(),
            &mut units,
            &mut r.fact_origins,
            &mut ds,
        );
        assert_eq!(ds.len(), 1);
        assert_eq!(units.is_empty(), !earlier);
        assert_eq!(r.fact_origins.is_empty(), earlier);
        assert_eq!(from_xml(&to_xml(&doc)), Ok(doc));
    }
}

#[test]
fn demoted_anchor_only_carriers_and_gfm_tables_remain_representable() {
    let mut r = lower_blocks_with_origins(
        "@fact:X\n\n- [X] @fact:Y\n\nh1 | h2\n--- | ---\nname | @fact:C cell @status:test",
        "f",
        1,
    );
    assert!(r.diagnostics.is_empty());
    let mut doc = SpecDoc {
        preamble: r.blocks,
        ..Default::default()
    };
    assert!(matches!(&doc.preamble[1].block,Block::List{items,..} if items[0].text=="[X]"));
    assert!(matches!(&doc.preamble[2].block,Block::Table{rows} if rows[1][1].text=="cell"));
    validate_document_namespace(
        &mut doc,
        "f",
        None,
        &["X".to_owned()].into(),
        &mut vec![],
        &mut r.fact_origins,
        &mut r.diagnostics,
    );
    assert_eq!(r.diagnostics.len(), 1);
    assert_eq!(from_xml(&to_xml(&doc)), Ok(doc));
}
