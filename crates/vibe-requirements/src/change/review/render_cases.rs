specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-MARKDOWN-FORM");

use super::{ChangeReviewReport, OpenQuestion, ReviewOperation, render_markdown, render_text};
use crate::change::{Freshness, OperationOutcome, WouldDrop, WritablePreview};
use crate::coverage::{CoverageRow, CoverageSnapshot, provider::MapState};

const TARGET: &str = "spec://org.fixture/alpha/common/SESSION#R";

fn report() -> ChangeReviewReport {
    ChangeReviewReport {
        protocol: "vibe-change-review/1",
        change: "shorten".into(),
        target_ref: "working-tree".into(),
        target_oid: None,
        aggregate_freshness: Freshness::Stale,
        writable_preview: WritablePreview::UncheckedRefusedPlan,
        operations: vec![],
        affected_addresses: vec![],
        new_addresses: vec![],
        would_drop: vec![],
        open_questions: vec![],
        coverage: None,
        coverage_snapshot: None,
        diagnostics: vec![],
    }
}

fn refused() -> ReviewOperation {
    ReviewOperation {
        id: "op-1".into(),
        class: "replace",
        target: TARGET.into(),
        parent: None,
        old_parent: None,
        rename_target: None,
        freshness: Freshness::Stale,
        outcome: OperationOutcome::Refused,
        code: Some("stale-base".into()),
        base_pin: None,
        current_digest: None,
        planned_digest: None,
        diff_mode: "two-way",
        pinned_base_status: Some("unavailable".into()),
        before_text: None,
        after_text: None,
        pinned_base_text: None,
        unified_diff: None,
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-TEXT-FORM")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-MARKDOWN-FORM")]
fn text_and_markdown_render_diffs_and_snapshot_without_replanning() {
    let mut r = report();
    assert!(render_text(&r).ends_with(" operations=0\n"));
    let md = render_markdown(&r);
    for omitted in ["Commit:", "## ", "ready", "approved"] {
        assert!(!md.contains(omitted));
    }
    r.operations.push(refused());
    assert_eq!(
        render_text(&r),
        concat!(
            "change-review: change=shorten target=working-tree freshness=stale writable_preview=unchecked-refused-plan operations=1\n",
            "op-1 replace spec://org.fixture/alpha/common/SESSION#R outcome=refused code=stale-base diff=two-way\n",
            "base text unavailable\n"
        )
    );
    let md = render_markdown(&r);
    assert!(md.starts_with("# Change review — shorten\n"));
    for line in [
        "Target: working-tree",
        "Freshness: stale",
        "Writable preview: unchecked-refused-plan",
        "Outcome: refused",
        "Code: stale-base",
        "base text unavailable",
    ] {
        assert!(md.lines().any(|s| s == line), "{line}");
    }
    assert!(!md.contains("```"));

    let diff = "--- current\n+++ planned\n@@ -0,0 +1,1 @@\n+``` [raw](url)\n";
    for (class, proposed, text_block, md_block) in [
        ("move", "", "```\n```\n".to_owned(), None),
        (
            "rename",
            diff,
            format!("````\n{diff}````\n"),
            Some(format!("````diff\n{diff}````\n")),
        ),
    ] {
        let op = &mut r.operations[0];
        op.class = class;
        op.outcome = OperationOutcome::Apply;
        op.code = None;
        op.pinned_base_status = None;
        op.unified_diff = Some(proposed.into());
        op.parent = Some("new-parent".into());
        op.rename_target = Some("new*key".into());
        let text = render_text(&r);
        assert!(text.contains("outcome=apply code=- diff=two-way\n"));
        assert!(text.ends_with(&text_block));
        let md = render_markdown(&r);
        assert!(!md.contains("Code:"));
        if let Some(block) = md_block {
            assert!(md.ends_with(&block));
            assert!(md.contains("Destination key: new\\*key\n"));
            assert!(!md.contains("parent:"));
        } else {
            assert!(!md.contains("```"));
            assert!(md.contains("Old parent: -\n"));
            assert!(md.contains("Destination parent: new-parent\n"));
            assert!(!md.contains("Destination key:"));
        }
    }
    r.operations.clear();
    r.target_ref = "main".into();
    let oid = "f".repeat(40);
    r.target_oid = Some(oid.clone());
    r.coverage = Some(vec![]);
    r.coverage_snapshot = Some(CoverageSnapshot {
        evaluation_ref: "main".into(),
        evaluation_oid: Some(oid.clone()),
        map_source: "host_map",
        map_tree: "working-tree",
        map_head: None,
        map_state: MapState::Unknown,
        evidence_policy: "suppressed-replay",
    });
    r.would_drop.push(WouldDrop {
        operation: "op-1".into(),
        target: TARGET.into(),
        missing: vec!["a".into(), "b".into()],
    });
    r.open_questions.push(OpenQuestion {
        id: "q".into(),
        state: "open".into(),
        about: None,
        text: "Keep [x](url)?\n## <tag>".into(),
    });
    let drop = format!("would drop op-1: {TARGET} missing=a,b");
    let snapshot = format!(
        "evaluation_ref=main evaluation_oid={oid} map_source=host_map map_tree=working-tree map_head=- map_state=unknown evidence_policy=suppressed-replay"
    );
    let text = render_text(&r);
    assert!(text.ends_with(&format!(
        "{drop}\nquestion q state=open: Keep [x](url)? ## <tag>\n{snapshot}\n"
    )));
    let md = render_markdown(&r);
    assert!(md.contains(&format!("Commit: {oid}\n")));
    assert!(md.contains(&format!("## Would drop\n\n- {drop}\n")));
    assert!(md.contains(
        "## Open questions\n\n- question q state=open: Keep \\[x\\](url)? \\## &lt;tag&gt;\n"
    ));
    assert!(md.ends_with(&format!("## Coverage\n\n- {snapshot}\n")));
    r.coverage.as_mut().unwrap().push(CoverageRow {
        address: TARGET.into(),
        coverage_state: "present-no-verifies-edge".into(),
        edges: vec![],
        observations: vec![],
    });
    for output in [render_text(&r), render_markdown(&r)] {
        assert!(output.ends_with(&format!("{TARGET} state=present-no-verifies-edge\n")));
    }
}
