//! OpenSpec 2.2 enriched owners, source spans and fold verification.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#OPENSPEC-VIBESPECDOC-ENRICHMENT");

use vibe_dialect::{
    Lowered, LoweredDocument, LoweredOperation, PlannedDigest, PlannedOperation, Severity,
    SourceFile, SourceTree, openspec, patch_backend, verify_patch,
};
use vibe_specdoc::{
    doc::{Block, Section},
    from_xml, to_xml, unit_digest,
};

const BASE: &str = "specs/session/spec.md";
const DELTA: &str = "changes/update/specs/session/spec.md";
const CLOSED: &str = "changes/archive/old/specs/session/spec.md";
const INTRO: &str = "## Purpose\nThe session capability keeps the application available to its current user.\n## Requirements\n";
const TARGET: &str = "spec://org.fixture/alpha/common/SESSION#MUST";

fn tree(files: &[(&str, &str)]) -> SourceTree {
    SourceTree {
        files: files
            .iter()
            .map(|(p, s)| SourceFile {
                path: p.to_string(),
                bytes: s.as_bytes().into(),
            })
            .collect(),
    }
}
fn document<'a>(lowered: &'a Lowered, path: &str) -> &'a LoweredDocument {
    let d = lowered.documents.iter().find(|d| d.source == path).unwrap();
    assert_eq!(from_xml(&to_xml(&d.doc)).unwrap(), d.doc);
    d
}
fn plan(op: &LoweredOperation) -> PlannedOperation {
    PlannedOperation {
        id: op.id.clone(),
        class: op.class,
        document: op.document.clone(),
        target: op.target.clone(),
        parent: op.parent.clone(),
        to_key: op.to_key.clone(),
        reason: op.reason.clone(),
        heir: op.heir.clone(),
        payload: op.payload.clone(),
        source: op.source.clone(),
        start_line: op.start_line,
        end_line: op.end_line,
    }
}
fn spans(d: &LoweredDocument) -> Vec<(&str, u32, u32)> {
    d.fact_origins
        .iter()
        .map(|f| (f.id.as_str(), f.start_line, f.end_line))
        .collect()
}

#[test]
fn vanilla_openspec_corpora_and_upstream_recordings_unchanged() {
    const NEW: &str = "changes/add-notifications/specs/notifications/spec.md";
    let input = tree(&[
        (
            BASE,
            include_str!("corpus/openspec/2.2/new-capability/input/specs/session/spec.md"),
        ),
        (
            NEW,
            include_str!(
                "corpus/openspec/2.2/new-capability/input/changes/add-notifications/specs/notifications/spec.md"
            ),
        ),
    ]);
    let before = openspec::lower(&input);
    let baseline = document(&before, BASE);
    assert!(baseline.fact_origins.is_empty());
    assert_eq!(
        to_xml(&baseline.doc),
        include_str!("corpus/openspec/2.2/new-capability/expected/lowered/session.xml")
    );
    assert_eq!(
        to_xml(&document(&before, NEW).doc),
        include_str!(
            "corpus/openspec/2.2/new-capability/expected/lowered/changes/add-notifications/notifications.xml"
        )
    );
    let ops = before.changes[0]
        .operations
        .iter()
        .map(plan)
        .collect::<Vec<_>>();
    let edits = patch_backend("openspec", "2.2")
        .unwrap()
        .plan(&input, &ops)
        .unwrap();
    assert_eq!(edits.len(), 1);
    assert_eq!(
        edits[0].replacement,
        include_bytes!(
            "corpus/openspec/2.2/new-capability/upstream/after/specs/notifications/spec.md"
        )
    );
}

#[test]
fn openspec_purpose_requirement_and_scenario_enrich_facts_code_facts_status_and_relations() {
    let text = format!(
        "## Purpose\n\n@status:spec/done\n@relates:references {TARGET}\n\n##PUR short\n## Requirements\n### Requirement: Login\n@status:impl/work\n@relates:refines {TARGET}\n\n@fact/code:EXAMPLE code\n```rs\nrun()\n```\n#### Scenario: Works\n<status stage=\"test\" state=\"done\"/>\n\n@relates:serves {TARGET}\n> @fact:SC condition\n"
    );
    let lower = openspec::lower(&tree(&[(BASE, &text)]));
    let d = document(&lower, BASE);
    assert_eq!(
        spans(d),
        [("PUR", 6, 6), ("EXAMPLE", 12, 15), ("SC", 20, 20)]
    );
    let req = &d.doc.sections[1].sections[0];
    assert_eq!(req.key.as_deref(), Some("Login"));
    for owner in [&d.doc.sections[0], req, &req.sections[0]] {
        assert!(owner.status.is_some());
        assert_eq!(owner.relations.len(), 1);
        assert_eq!(owner.relations[0].target, TARGET);
    }
    assert!(
        matches!(&req.blocks[1].block,Block::Fence{fact:Some(id),text,..} if id=="EXAMPLE" && text=="run()")
    );
    let codes: Vec<_> = lower.diagnostics.iter().map(|d| d.code).collect();
    assert!(
        codes.contains(&"short-purpose") && codes.contains(&"no-modal-word"),
        "{codes:?}"
    );
    assert!(
        !lower
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error)
    );
    let invalid = text.replace(
        "@status:impl/work",
        "@status:impl/work\n@status:test/done\n@relates:bogus target",
    );
    let lower = openspec::lower(&tree(&[(BASE, &invalid)]));
    let errors: Vec<_> = lower
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| (d.code, d.start_line, d.end_line))
        .collect();
    assert_eq!(
        errors,
        [
            ("unsupported-construct", Some(10), Some(10)),
            ("unsupported-construct", Some(11), Some(11))
        ]
    );
    document(&lower, BASE);
}

#[test]
fn openspec_extra_h2_brace_attributes_and_reserved_id_refusal() {
    let text = format!(
        "## Notes {{#GUIDE kind=guide key=\"Manual\" label=\"ui:notes\"}}\n@status:spec/done\n@relates:references {TARGET}\nNotes.\n## Illegal {{#Purpose}}\n## Illegal {{#Requirements}}\n## Broken {{#BAD kind=bogus}}\n## Anonymous\n@relates:references {TARGET}\n{INTRO}### Requirement: R\nIt SHALL run.\n#### Scenario: Example\nok"
    );
    let lower = openspec::lower(&tree(&[(BASE, &text)]));
    let d = document(&lower, BASE);
    let notes = &d.doc.sections[0];
    assert_eq!(notes.title, "Notes");
    assert_eq!(notes.id.as_deref(), Some("GUIDE"));
    assert_eq!(notes.kind, Some(vibe_specdoc::UnitKind::Guide));
    assert_eq!(notes.key.as_deref(), Some("Manual"));
    assert_eq!(notes.label, ["ui:notes"]);
    assert!(notes.status.is_some());
    assert_eq!(notes.relations.len(), 1);
    assert_eq!((d.units[0].start_line, d.units[0].end_line), (1, 4));
    assert!(d.units[0].attrs.is_empty());
    assert!(d.doc.sections[1..5].iter().all(|s| s.id.is_none()));
    for (line, code) in [
        (5, "invalid-key"),
        (6, "invalid-key"),
        (7, "unsupported-construct"),
        (9, "unsupported-construct"),
    ] {
        assert!(
            lower
                .diagnostics
                .iter()
                .any(|d| d.severity == Severity::Error
                    && d.code == code
                    && d.start_line == Some(line))
        );
    }
}

#[test]
fn openspec_document_and_tombstone_id_collisions_report_duplicate_key_and_keep_valid_xml() {
    let base = format!(
        "## Notes {{#Login}}\n@fact:Login-s-Works earlier than structural scenario\n\n@fact/code:Retired live fact\n```rs\nx\n```\n{INTRO}### Requirement: Login\nIt SHALL run.\n#### Scenario: Works\nworks"
    );
    let archive = "## REMOVED Requirements\n### Requirement: Retired\n## ADDED Requirements\n### Requirement: Existing\n@fact:Existing MUST lose.\n#### Scenario: Works\nok";
    let delta = archive.replace("Retired", "Other");
    let lower = openspec::lower(&tree(&[(BASE, &base), (CLOSED, archive), (DELTA, &delta)]));
    let d = document(&lower, BASE);
    assert_eq!(spans(d), [("Retired", 4, 7)]);
    assert!(d.doc.sections[0].id.is_none());
    // A fold operating on the in-memory pivot has no line sidecar.
    let mut folded = d.doc.clone();
    let fates = [("Retired".into(), openspec::archive::Fate::Removed(None))].into();
    openspec::archive::add_tombstones(&mut folded, &fates);
    assert_eq!(folded, d.doc);
    let reqs = &d.doc.sections.last().unwrap().sections;
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].id.as_deref(), Some("Login"));
    assert_eq!(reqs[0].sections[0].id.as_deref(), Some("Login-s-Works"));
    assert_eq!(d.units.iter().filter(|u| u.id == "Login").count(), 1);
    let duplicate = |path, severity, start, end| {
        lower.diagnostics.iter().any(|d| {
            d.file.as_deref() == Some(path)
                && d.code == "duplicate-key"
                && d.severity == severity
                && d.start_line == Some(start)
                && d.end_line == Some(end)
        })
    };
    assert!(duplicate(BASE, Severity::Error, 1, 7));
    assert!(duplicate(BASE, Severity::Error, 2, 2));
    assert!(duplicate(BASE, Severity::Error, 4, 7));
    for (path, severity) in [(CLOSED, Severity::Info), (DELTA, Severity::Error)] {
        assert!(duplicate(path, severity, 5, 5));
        assert!(document(&lower, path).fact_origins.is_empty());
    }
}

fn rich(name: &str, prefix: &str, code: &str) -> String {
    format!(
        "### Requirement: {name}\n@status:spec/done\n@relates:references {TARGET}\n##{prefix}R It SHALL run.\n\n@fact/code:{prefix}C example\n```rs\n{code}\n```\n\n- @fact:{prefix}L item\n- [x] @fact:{prefix}T done\n\n| key |\n| --- |\n| @fact:{prefix}V value |\n\n> @fact:{prefix}Q quote\n#### Scenario: Works\n@status:test/done\n@fact:{prefix}S check\n"
    )
}
fn plain(name: &str) -> String {
    format!("### Requirement: {name}\nIt SHALL run.\n#### Scenario: Works\nok\n")
}
fn req<'a>(d: &'a LoweredDocument, name: &str) -> &'a Section {
    d.doc
        .sections
        .iter()
        .flat_map(|s| &s.sections)
        .find(|s| s.id.as_deref() == Some(name))
        .unwrap()
}

#[test]
fn openspec_patch_and_post_verify_preserve_and_hash_rich_vibe_facts() {
    let base = [
        INTRO.into(),
        plain("Grow"),
        rich("Edit", "E", "before"),
        rich("Strip", "S", "strip"),
        rich("Retire", "D", "remove"),
        rich("Rename", "R", "retain"),
    ]
    .concat();
    let delta = ["## ADDED Requirements\n".into(),rich("New","N","new"),"## MODIFIED Requirements\n".into(),rich("Grow","G","grow"),rich("Edit","E","after"),plain("Strip"),"## REMOVED Requirements\n### Requirement: Retire\n## RENAMED Requirements\n- FROM: `### Requirement: Rename`\n- TO: `### Requirement: Renamed`\n".into()].concat();
    let input = tree(&[(BASE, &base), (DELTA, &delta)]);
    let before = openspec::lower(&input);
    assert!(
        !before
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error),
        "{:?}",
        before.diagnostics
    );
    let old = document(&before, BASE);
    let change = document(&before, DELTA);
    assert_eq!(change.fact_origins.len(), 21);
    for (name, prefix) in [("New", "N"), ("Grow", "G"), ("Edit", "E")] {
        for suffix in ["R", "C", "L", "T", "V", "Q", "S"] {
            let id = format!("{prefix}{suffix}");
            let f = change.fact_origins.iter().find(|f| f.id == id).unwrap();
            assert!(
                delta
                    .lines()
                    .nth(f.start_line as usize - 1)
                    .unwrap()
                    .contains(&id)
            );
        }
        assert!(req(change, name).status.is_some());
    }
    let ops: Vec<_> = before.changes[0].operations.iter().map(plan).collect();
    assert_eq!(ops.len(), 6);
    let digest = |id: &str, s: &Section| PlannedDigest {
        document: "session".into(),
        id: id.into(),
        digest: unit_digest(s),
    };
    let mut planned: Vec<_> = ["New", "Grow", "Edit", "Strip"]
        .iter()
        .map(|id| digest(id, req(change, id)))
        .collect();
    for id in ["Grow", "Edit", "Strip"] {
        assert_ne!(unit_digest(req(old, id)), unit_digest(req(change, id)));
    }
    let mut renamed = req(old, "Rename").clone();
    renamed.id = Some("Renamed".into());
    renamed.key = renamed.id.clone();
    renamed.title = "Renamed".into();
    renamed.sections[0].id = Some("Renamed-s-Works".into());
    planned.push(digest("Renamed", &renamed));
    let edits = patch_backend("openspec", "2.2")
        .unwrap()
        .plan(&input, &ops)
        .unwrap();
    let verified = verify_patch(
        &openspec::OpenSpec22,
        &input,
        &before,
        &edits,
        &ops,
        &planned,
    )
    .unwrap();
    assert!(verified.mismatches.is_empty(), "{:?}", verified.mismatches);
    let after = document(&verified.lowered, BASE);
    assert_eq!(after.fact_origins.len(), 28);
    assert_eq!(req(after, "Renamed"), &renamed);
    assert!(
        !after
            .units
            .iter()
            .any(|u| u.id == "Retire" || u.id == "Rename")
    );
    assert_eq!(req(after, "Strip"), req(change, "Strip"));
}
