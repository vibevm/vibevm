specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#UNIFIED-SPECDOC-IN-DIALECTS");

use crate::UnitKind;
use crate::dialect_fragment::*;

#[test]
fn owner_meta_and_heading_brace_parsers() {
    assert!(
        matches!(parse_owner_meta_line("@status:impl/done"),OwnerMetaLine::Status(s) if s.state.to_string()=="done")
    );
    assert!(matches!(
        parse_owner_meta_line("<status stage=\"impl\" state=\"done\"/>"),
        OwnerMetaLine::Status(_)
    ));
    assert!(matches!(
        parse_owner_meta_line("@relates:references spec://example/unit/doc#R"),
        OwnerMetaLine::Relation(_)
    ));
    for input in [
        "@relates:nope nowhere",
        "@status:wrong",
        "<status unknown=\"1\"/>",
    ] {
        assert!(matches!(
            parse_owner_meta_line(input),
            OwnerMetaLine::Invalid(_)
        ));
    }
    assert_eq!(
        parse_owner_meta_line("ordinary"),
        OwnerMetaLine::NotMetadata
    );
    assert_eq!(
        parse_heading_brace_attrs("A {literal}"),
        HeadingBraceOutcome::Plain
    );
    assert!(matches!(
        parse_heading_brace_attrs("A {#s kind=nope}"),
        HeadingBraceOutcome::Invalid(_)
    ));
    assert_eq!(
        parse_heading_brace_attrs("A {#S kind=req key=\"two words\" label=\"dialect:one\"}"),
        HeadingBraceOutcome::Parsed {
            clean_title: "A".into(),
            id: "S".into(),
            kind: Some(UnitKind::Req),
            key: Some("two words".into()),
            labels: vec!["dialect:one".into()]
        }
    );
}

#[test]
fn selects_only_carrier_directives_in_grammar_positions() {
    for plain in [
        "`@fact:X`",
        "@alice",
        "@fission-ai/openspec",
        "@param",
        "mail a@spec",
        "## Heading",
        "see ##ID",
        r#"{"k":"{#v}"}"#,
        "a @impl here",
        "@spec://where",
        "@spec-tools",
        "```\n@fact:X\n```",
        "``one ` @fact:X``",
    ] {
        assert!(!has_vibe_carrier_directive(plain), "{plain}");
    }
    for rich in [
        "##ID",
        "@fact:X",
        "@fact/code:X",
        "@status:nope",
        "@fact:",
        "@requires:",
        "@impl/done begin",
        "finish @spec",
        "<status stage=\"impl\" state=\"done\"/>",
        "- [X] @fact:T task",
        "| H |\n|---|\n| ##CELL |",
    ] {
        assert!(has_vibe_carrier_directive(rich), "{rich}");
    }
}
