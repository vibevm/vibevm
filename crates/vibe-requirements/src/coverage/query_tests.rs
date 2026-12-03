specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-REPORT");
use crate::{
    change::documents_cases::{ADDR, ID, project},
    coverage::{provider::*, *},
};
use std::{cell::Cell, fs, path::Path, process::Command};
use vibe_core::manifest::SpecFormat::Markdown;
use vibe_workspace::Workspace;

struct Provider(Cell<usize>, MapObservation);
impl TraceCoverageProvider for Provider {
    fn snapshot(&self, _: &Path) -> Result<MapObservation, CoverageError> {
        self.0.set(self.0.get() + 1);
        Ok(self.1.clone())
    }
}
fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap().trim().into()
}
fn commit_fixture(root: &Path) -> String {
    git(root, &["init", "-q"]);
    git(root, &["add", "."]);
    git(
        root,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "fixture",
        ],
    );
    git(root, &["rev-parse", "HEAD"])
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR")]
fn prefix_witness_ignores_only_generated_boot_files() {
    use vibe_core::layout;
    let host = crate::tests_query::project("# Host\n");
    let root = host.path();
    let boot = root.join(layout::current_boot_dir());
    fs::create_dir_all(&boot).unwrap();
    fs::write(root.join(layout::current_boot_index()), "# Index\n").unwrap();
    fs::write(root.join(layout::current_boot_static_md()), "# Static\n").unwrap();
    fs::write(root.join(layout::current_boot_static_xml()), "<static/>\n").unwrap();
    fs::write(
        boot.join("RULE.xml"),
        "<spec xmlns='https://vibevm.org/spec/1'><R title='Rule' kind='req'/></spec>",
    )
    .unwrap();
    let head = commit_fixture(root);
    let selected = Workspace::discover_selected(root).unwrap();
    let provider = Provider(
        Cell::default(),
        MapObservation {
            head: Some(head.clone()),
            state: MapState::Clean,
            addresses: Default::default(),
            edges: vec![],
            items: vec![],
        },
    );
    let q = CoverageQuery {
        change: None,
        prefix: Some("spec://org.example/demo/boot/".into()),
    };
    let report = coverage_query(&selected, &q, Markdown, &[], "2026-12-03", &provider).unwrap();
    assert_eq!(report.rows.len(), 1);
    assert_eq!(
        report.rows[0].address,
        "spec://org.example/demo/boot/RULE#R"
    );
    assert_eq!(report.snapshot.evaluation_oid, Some(head));
    assert_eq!(report.snapshot.evidence_policy, "eligible");
}

fn installed_markdown_requirement() {
    let host = crate::tests_query::project("# Host\n");
    let source = tempfile::tempdir().unwrap();
    fs::write(source.path().join("vibe.toml"), "[package]\nkind='feat'\ngroup='org.example'\nname='pkg'\nversion='1.0.0'\n[[package.sources]]\nfile='RULE.xml'\nmedia='application/xml'\ninterpretation='vibe-spec'\nrole='spec'\nloading='explicit'\n").unwrap();
    fs::write(source.path().join("RULE.xml"), "<spec xmlns='https://vibevm.org/spec/1'><title>Rules</title><REAL title='Real' kind='req'/></spec>").unwrap();
    vibe_workspace::vibedeps::materialise_with_spec_format(
        host.path(),
        &vibe_core::Group::parse("org.example").unwrap(),
        "pkg",
        &"1.0.0".parse().unwrap(),
        source.path(),
        vibe_workspace::vibedeps::CopyMode::Copy,
        Markdown,
        &vibe_core::ContentHash::from_validated(format!("sha256:{}", "a".repeat(64))),
    )
    .unwrap();
    crate::tests_query::write_lock(host.path(), false);
    let selected = Workspace::discover_selected(host.path()).unwrap();
    let q = CoverageQuery {
        prefix: Some("spec://org.example/pkg/".into()),
        change: None,
    };
    let p = Provider(
        Cell::default(),
        MapObservation {
            head: None,
            state: MapState::Unknown,
            addresses: Default::default(),
            edges: vec![],
            items: vec![],
        },
    );
    let r = coverage_query(&selected, &q, Markdown, &[], "2026-12-03", &p).unwrap();
    assert_eq!(r.rows[0].address, "spec://org.example/pkg/RULE#REAL");
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-REPORT")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR")]
fn coverage_report_uses_complete_denominator_and_labels_replay() {
    installed_markdown_requirement();
    let prefix = |p: &str| CoverageQuery {
        change: None,
        prefix: Some(p.into()),
    };
    for p in [
        "spec://org.fixture/a b",
        "spec://org.fixture/a\u{1}",
        "spec://org.fixture//bad",
        "spec://org.fixture/p/D#a##b",
        "spec://org.fixture/p/D#2",
    ] {
        assert!(validate_query(&prefix(p)).is_err())
    }
    for p in [
        "spec://",
        "spec://org.fixture/",
        "spec://org.fixture/p/D#A.",
    ] {
        validate_query(&prefix(p)).unwrap()
    }
    let spec = |body: &str| format!("<spec xmlns=\"https://vibevm.org/spec/1\">{body}</spec>");
    let reqs = (0..257)
        .map(|i| format!("<R{i:03} title='R{i:03}' kind='req'/>"))
        .collect::<String>();
    let doc = spec(&format!(
        "<PLAIN title='Plain'>{reqs}</PLAIN><OLD title='Old' kind='req'><status stage='spec' state='void'/></OLD><SC title='Scenario' kind='scenario'/>"
    ));
    let doc = vibe_specdoc::to_xml(&vibe_specdoc::from_xml(&doc).unwrap());
    let payload = spec("<NEW title='New' kind='req'/>");
    let pin =
        vibe_specdoc::unit_digest(&vibe_specdoc::from_xml(&doc).unwrap().sections[0].sections[0]);
    let delta = format!(
        "schema=1\n[[operation]]\nid='op-1'\nclass='remove'\ntarget='{ADDR}#R000'\nbase='{pin}'\n[[operation]]\nid='op-2'\nclass='add'\ntarget='{ADDR}#NEW'\nparent='{ADDR}#PLAIN'\nbase='absent'\npayload='payload/op-2.xml'\n"
    );
    let root = project(&delta, &[("op-2.xml", &payload)], &doc);
    let root = root.path();
    let selected = Workspace::discover_selected(root).unwrap();
    let mut provider = Provider(
        Cell::default(),
        MapObservation {
            head: None,
            state: MapState::Unknown,
            addresses: Default::default(),
            edges: vec![],
            items: vec![],
        },
    );
    let run = |q: &CoverageQuery, e: &[EvidenceRecord], p: &Provider| {
        coverage_query(&selected, q, Markdown, e, "2026-12-03", p).unwrap()
    };
    let q = prefix("spec://");
    let r = run(&q, &[], &provider);
    assert_eq!(provider.0.get(), 1);
    let text = render_text(&r);
    assert!(text.starts_with("coverage: denominator=prefix rows=257\nevaluation_ref=working-tree evaluation_oid=- map_source=host_map map_tree=working-tree map_head=- map_state=unknown evidence_policy=suppressed-unknown\n"),"{text}");
    assert!(
        r.rows
            .iter()
            .enumerate()
            .all(|(i, r)| r.address == format!("{ADDR}#R{i:03}")
                && r.coverage_state == "target-missing-from-map"
                && r.edges.is_empty()
                && r.observations.is_empty())
    );
    let json = serde_json::to_string(&r).unwrap();
    assert!(json.starts_with("{\"protocol\":\"vibe-coverage-report/1\",\"denominator\":\"prefix\",\"change\":null,\"prefix\":\"spec://\",\"head\":null,\"snapshot\":{\"evaluation_ref\":\"working-tree\",\"evaluation_oid\":null,\"map_source\":\"host_map\",\"map_tree\":\"working-tree\",\"map_head\":null,\"map_state\":\"unknown\",\"evidence_policy\":\"suppressed-unknown\"},\"rows\":["));
    let head = commit_fixture(root);
    provider.1.head = Some(head.clone());
    provider.1.state = MapState::Clean;
    assert_eq!(run(&q, &[], &provider).snapshot.evidence_policy, "eligible");
    let change = CoverageQuery {
        change: Some(ID.into()),
        prefix: None,
    };
    let r = run(&change, &[], &provider);
    assert_eq!(r.snapshot.evidence_policy, "eligible");
    assert_eq!(
        r.rows.iter().map(|r| &r.address).collect::<Vec<_>>(),
        [&format!("{ADDR}#NEW"), &format!("{ADDR}#R000")]
    );
    let held = super::evaluate(&selected, ID, Some("HEAD"), "2026-12-03").unwrap();
    let r = coverage_for_evaluation(
        root,
        ID,
        &held.evaluation.affected_addresses,
        &held.evaluation.new_addresses,
        &held.target,
        &held.witness,
        &provider,
    )
    .unwrap();
    assert_eq!(
        snapshot_line(&r.snapshot),
        format!(
            "evaluation_ref=HEAD evaluation_oid={head} map_source=host_map map_tree=working-tree map_head={head} map_state=clean evidence_policy=suppressed-replay"
        )
    );
    let path = vibe_core::layout::current_specs_root().join("common/SESSION.xml");
    git(
        root,
        &["update-index", "--assume-unchanged", path.to_str().unwrap()],
    );
    fs::write(root.join(path), doc.replace("Plain", "Different")).unwrap();
    assert!(git(root, &["status", "--porcelain"]).is_empty());
    let a = format!("{ADDR}#R000");
    provider.1.addresses.insert(a.clone());
    provider.1.items.push(MapItem {
        crate_name: "c".into(),
        symbol: "mod::test".into(),
        file: "src/lib.rs".into(),
        line: 1,
    });
    provider.1.edges.push(MappedEdge {
        address: a,
        item: Some(0),
        edge: CoverageEdge {
            crate_name: "c".into(),
            symbol: "mod::test".into(),
            file: "src/lib.rs".into(),
            line: 1,
            verb: "verifies".into(),
        },
    });
    let evidence = [EvidenceRecord {
        commit: head,
        run_id: "run".into(),
        crate_name: "c".into(),
        symbol: "mod::test".into(),
        outcome: "pass".into(),
    }];
    for q in [&q, &change] {
        let r = run(q, &evidence, &provider);
        assert_eq!(r.snapshot.evaluation_oid, None);
        assert_eq!(r.snapshot.evidence_policy, "suppressed-unknown");
        assert!(
            r.rows
                .iter()
                .any(|r| r.coverage_state == "edge-present-run-not-observed"
                    && r.observations.is_empty())
        );
    }
}
