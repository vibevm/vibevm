//! The units query over the requirements query's sources (PROP-078 §8).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-SOURCES");
use super::*;

const OPEN_DOC: &str = "changes/chg-0123456789abcdef0123456789abcdef/payload/op-1.xml";
fn write(root: &Path, rel: &str, body: &str) {
    let p = root.join(vibe_core::layout::current_specs_root()).join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, body).unwrap();
}
fn address(doc: &str, id: &str) -> String {
    vibe_facts::address_prefix(
        "org.example/demo",
        &vibe_core::machine_json_path(&vibe_core::layout::current_specs_root().join(doc)),
    )
    .unwrap()
        + id
}
fn context(root: &Path, format: Option<SpecFormat>) -> UnitsContext {
    UnitsContext {
        selected_root: root.into(),
        observed_at: "2026-01-01T00:00:00Z".parse().unwrap(),
        materialized_format: format,
    }
}
fn fixture() -> tempfile::TempDir {
    let root = project("# Rules\n\n@fact:A a.\n");
    write(root.path(), "common/SESSION.xml", SESSION);
    write(
        root.path(),
        "common/POLICY.md",
        "# Policy\n\n@fact:LIMIT Fifteen minutes. @status:spec/done\n",
    );
    write(root.path(), OPEN_DOC, OPENED);
    root
}
fn installed_units_fixture() -> tempfile::TempDir {
    let root = project("# Rules\n\n@fact:A a.\n");
    let source = tempfile::tempdir().unwrap();
    let rel = "rules/POLICY.payload";
    write(source.path(), rel, PACKAGE_POLICY);
    let path = vibe_core::machine_json_path(&vibe_core::layout::current_specs_root().join(rel));
    fs::write(source.path().join("vibe.toml"),format!("[package]\nkind='feat'\ngroup='org.example'\nname='pkg'\nversion='1.0.0'\n[[package.sources]]\nfile='{path}'\nmedia='application/xml'\ninterpretation='vibe-spec'\nrole='spec'\nloading='explicit'\n")).unwrap();
    vibe_workspace::vibedeps::materialise_with_spec_format(
        root.path(),
        &vibe_core::Group::parse("org.example").unwrap(),
        "pkg",
        &"1.0.0".parse().unwrap(),
        source.path(),
        vibe_workspace::vibedeps::CopyMode::Copy,
        SpecFormat::Xml,
        &vibe_core::ContentHash::from_validated(format!("sha256:{}", "a".repeat(64))),
    )
    .unwrap();
    write_lock(root.path(), false);
    root
}
fn ids(r: &UnitsReport) -> Vec<&str> {
    r.units.iter().map(|u| u.address.as_str()).collect()
}
#[test]
fn the_report_lists_kinded_units_sorted_by_address() {
    let root = fixture();
    let r = units_query(&UnitsQuery::default(), &context(root.path(), None)).unwrap();
    assert_eq!(r.protocol, "vibe-units-report/1");
    let doc = "common/SESSION.xml";
    assert_eq!(
        ids(&r),
        [
            address(OPEN_DOC, "Opened"),
            address(doc, "Idle"),
            address(doc, "Kept"),
            address(doc, "Least")
        ]
    );
    let idle = &r.units[1];
    assert_eq!(idle.kind, "req");
    assert_eq!(idle.key.as_deref(), Some("Idle timeout"));
    assert_eq!(idle.label.as_deref(), Some("openspec:requirement"));
    assert!(idle.parent.is_none() && idle.origin.is_none());
    assert_eq!(idle.space, "baseline");
    assert!(idle.digest.starts_with("sha256:") && idle.digest.len() == 71);
    assert_eq!(
        (&*idle.source.kind, &*idle.source.package),
        ("host", "org.example/demo")
    );
    assert_eq!(
        idle.relations,
        [
            UnitRelation {
                verb: "refines".into(),
                target: address("common/POLICY.md", "LIMIT"),
                state: "resolved".into(),
                heir: None
            },
            UnitRelation {
                verb: "references".into(),
                target: address("common/POLICY.md", "Gone"),
                state: "missing".into(),
                heir: None
            }
        ]
    );
    assert_eq!(r.units[2].kind, "scenario");
    assert_eq!(r.units[2].parent.as_ref(), Some(&idle.address));
    assert_eq!(r.units[3].relations[0].target, address(doc, "Notes"));
    assert_eq!(r.units[3].relations[0].state, "resolved");
    assert_eq!(r.units[0].space, "change");
    assert!(r.diagnostics.is_empty() && !r.truncated);
    assert_eq!(
        r.query,
        UnitsQueryEcho {
            address_prefix: None,
            kind: None,
            space: None,
            key: None,
            limit: 100
        }
    );
}
#[test]
fn filters_join_with_and() {
    let root = fixture();
    let ctx = context(root.path(), None);
    let run =
        |p, k, s, key| units_query(&UnitsQuery::try_new(p, k, s, key, 100).unwrap(), &ctx).unwrap();
    let doc = "common/SESSION.xml";
    assert_eq!(
        ids(&run(None, Some("req"), None, None)),
        [address(OPEN_DOC, "Opened"), address(doc, "Idle")]
    );
    let baseline = run(None, Some("req"), Some("baseline"), None);
    assert_eq!(ids(&baseline), [address(doc, "Idle")]);
    assert_eq!(baseline.query.kind.as_deref(), Some("req"));
    assert_eq!(baseline.query.space.as_deref(), Some("baseline"));
    assert_eq!(
        ids(&run(None, None, None, Some("Active session is kept"))),
        [address(doc, "Kept")]
    );
    assert_eq!(
        ids(&run(
            Some("spec://org.example/demo/common/"),
            None,
            None,
            None
        )),
        [
            address(doc, "Idle"),
            address(doc, "Kept"),
            address(doc, "Least")
        ]
    );
}
#[test]
fn the_limit_cuts_in_address_order_and_says_so() {
    let root = fixture();
    let r = units_query(
        &UnitsQuery::try_new(None, None, None, None, 2).unwrap(),
        &context(root.path(), None),
    )
    .unwrap();
    assert_eq!(
        ids(&r),
        [
            address(OPEN_DOC, "Opened"),
            address("common/SESSION.xml", "Idle")
        ]
    );
    assert!(r.truncated);
}
#[test]
fn an_unavailable_package_gets_a_source_unavailable_diagnostic() {
    let root = fixture();
    write_lock(root.path(), false);
    let r = units_query(&UnitsQuery::default(), &context(root.path(), None)).unwrap();
    assert_eq!(r.units.len(), 4);
    assert_eq!(r.diagnostics,[vibe_dialect::Diagnostic{severity:vibe_dialect::Severity::Warning,code:vibe_dialect::diagnostic::SOURCE_UNAVAILABLE,message:"source `org.example/pkg` is unavailable (no-materialised-slot); it contributes no units".into(),file:None,start_line:None,end_line:None,address:None,fix:None}]);
}
#[test]
fn an_installed_package_contributes_its_units() {
    let root = installed_units_fixture();
    let r = units_query(
        &UnitsQuery::default(),
        &context(root.path(), Some(SpecFormat::Xml)),
    )
    .unwrap();
    assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
    assert_eq!(
        ids(&r),
        ["spec://org.example/pkg/rules/POLICY.payload#Limit"]
    );
    let u = &r.units[0];
    assert_eq!(u.kind, "req");
    assert_eq!(u.key.as_deref(), Some("Idle limit"));
    assert_eq!(u.space, "baseline");
    assert_eq!(
        (&*u.source.kind, &*u.source.package),
        ("package", "org.example/pkg")
    );
}
#[test]
fn the_observation_is_reproducible_and_shares_the_scope_digest() {
    let root = fixture();
    let mut ctx = context(root.path(), None);
    let q = UnitsQuery::default();
    let r = units_query(&q, &ctx).unwrap();
    assert_eq!(r, units_query(&q, &ctx).unwrap());
    ctx.observed_at = "2026-06-01T00:00:00Z".parse().unwrap();
    assert_eq!(
        r.observation.observation_id,
        units_query(&q, &ctx).unwrap().observation.observation_id
    );
    let filtered = units_query(
        &UnitsQuery::try_new(None, Some("req"), None, None, 100).unwrap(),
        &ctx,
    )
    .unwrap();
    assert_ne!(
        r.observation.observation_id,
        filtered.observation.observation_id
    );
    assert_eq!(
        r.observation.source_digest,
        filtered.observation.source_digest
    );
    let req = crate::query(
        &crate::RequirementsQuery::default(),
        &crate::QueryContext {
            selected_root: ctx.selected_root,
            observed_at: ctx.observed_at,
            lifecycle_run_id: None,
            materialized_format: None,
        },
        None,
    )
    .unwrap();
    assert_eq!(r.observation.source_digest, req.observation.source_digest);
}

use crate::tests_query::{project, write_lock};
use std::{fs, path::Path};
use vibe_core::manifest::SpecFormat;

const SESSION: &str = concat!(
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title id=\"session\">Session</title>\n",
    "  <Idle title=\"Idle\" kind=\"req\" key=\"Idle timeout\" label=\"openspec:requirement\">\n",
    "    <relates verb=\"refines\" ref=\"spec://org.example/demo/common/POLICY#LIMIT\"/>\n",
    "    <relates verb=\"references\" ref=\"spec://org.example/demo/common/POLICY#Gone\"/>\n",
    "    <p>The system SHALL end an idle session.</p>\n",
    "    <Kept title=\"Kept\" kind=\"scenario\" key=\"Active session is kept\">\n",
    "      <p>WHEN a request arrives THEN the session stays open.</p>\n",
    "    </Kept>\n",
    "  </Idle>\n",
    "  <Least title=\"Least\" kind=\"principle\">\n",
    "    <relates verb=\"refines\" ref=\"spec://org.example/demo/common/SESSION#Notes\"/>\n",
    "    <p>Grant only what a task needs.</p>\n",
    "  </Least>\n",
    "  <Notes title=\"Notes\">\n",
    "    <p>Plain notes.</p>\n",
    "  </Notes>\n",
    "</spec>\n",
);

const OPENED: &str = concat!(
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <Opened title=\"Opened\" kind=\"req\">\n",
    "    <p>The system SHALL keep a session open.</p>\n",
    "  </Opened>\n",
    "</spec>\n",
);

const PACKAGE_POLICY: &str = concat!(
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <Limit title=\"Limit\" kind=\"req\" key=\"Idle limit\">\n",
    "    <p>Sessions end after fifteen idle minutes.</p>\n",
    "  </Limit>\n",
    "</spec>\n",
);
