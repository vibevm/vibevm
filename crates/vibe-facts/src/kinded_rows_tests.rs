//! Rows of req and principle sections (PROP-078 ##REQUIREMENT-ROWS-FOR-KINDED-SECTIONS).
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-078#REQUIREMENT-ROWS-FOR-KINDED-SECTIONS"
);

use crate::scan_tests::{spec_rel, write_spec};
use crate::{
    AdoptionObservation, DeclaredDocumentObservation, FactEntry, FactOrigin, FactStatus, Registry,
    SourceKind, address_prefix, authored_facts, join_adoption, observe_declared_document,
    scan_authored_facts,
};

const P: &str = "spec://org.example/demo/common/SESSION#";

#[test]
#[specmark::verifies(
    "spec://org.vibevm.core/vibevm/common/PROP-078#REQUIREMENT-ROWS-FOR-KINDED-SECTIONS"
)]
fn req_and_principle_sections_become_rows_in_document_order() {
    let rows = authored_facts(&vibe_specdoc::from_xml(SESSION).unwrap(), P);
    assert_eq!(rows.len(), 3);
    for (row, (id, status)) in rows.iter().zip([
        ("Idle_timeout", None),
        ("IDLE-LIMIT", Some("spec/done")),
        ("Least_privilege", Some("impl/done")),
    ]) {
        assert_eq!(row.address, format!("{P}{id}"));
        assert_eq!(row.status, status.map(|s| FactStatus::parse(s).unwrap()));
        assert_eq!(row.requirements, None);
    }
}

#[test]
#[specmark::verifies(
    "spec://org.vibevm.core/vibevm/common/PROP-078#KINDED-SECTIONS-READ-XML-DIRECTLY"
)]
fn the_legacy_scan_reads_kinded_sections_from_the_xml() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(
        temp.path().join("vibe.toml"),
        "[project]\ngroup = \"org.example\"\nname = \"demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    write_spec(temp.path(), &spec_rel("common/SESSION.xml"), SESSION);
    let rows = scan_authored_facts(temp.path(), "org.example/demo", SourceKind::Host).unwrap();
    assert_eq!(rows.len(), 3);
    for (row, (id, status)) in rows.iter().zip([
        ("IDLE-LIMIT", Some("spec/done")),
        ("Idle_timeout", None),
        ("Least_privilege", Some("impl/done")),
    ]) {
        assert_eq!(row.address, format!("{P}{id}"));
        assert_eq!(row.status, status.map(|s| FactStatus::parse(s).unwrap()));
    }
}

#[test]
#[specmark::verifies(
    "spec://org.vibevm.core/vibevm/common/PROP-078#KINDED-SECTIONS-READ-XML-DIRECTLY"
)]
fn the_declared_reader_reads_kinded_sections_too() {
    let file = "vibevm/vibespecs/common/SESSION.xml";
    let package: vibe_core::manifest::PackageMeta = toml::from_str(&format!("name='demo'\ngroup='org.example'\nkind='flow'\nversion='1.0.0'\n[[sources]]\nfile='{file}'\nmedia='application/xml'\ninterpretation='vibe-spec'\nrole='spec'\nloading='scan'\n")).unwrap();
    let DeclaredDocumentObservation::Facts { facts, .. } =
        observe_declared_document(&package, file, Some(SESSION.as_bytes())).unwrap()
    else {
        panic!("expected authored facts")
    };
    let prefix = address_prefix("org.example/demo", file).unwrap();
    assert_eq!(
        facts.iter().map(|f| f.address.as_str()).collect::<Vec<_>>(),
        ["Idle_timeout", "IDLE-LIMIT", "Least_privilege"].map(|id| format!("{prefix}{id}"))
    );
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-078#KINDED-ROWS-ARE-ADOPTABLE")]
fn a_kinded_row_joins_the_adoption_registry_like_a_fact() {
    let temp = tempfile::tempdir().unwrap();
    let mut registry = Registry::default();
    let prefix = "spec://org.example/pkg/common/SESSION#";
    let address = format!("{prefix}Idle_timeout");
    let status = FactStatus::parse("impl/done").unwrap();
    registry
        .upsert(
            temp.path(),
            FactEntry {
                address: address.clone(),
                origin: FactOrigin::Package,
                package: Some("org.example/pkg".into()),
                status: Some(status),
                comment: None,
            },
        )
        .unwrap();
    let facts = authored_facts(&vibe_specdoc::from_xml(SESSION).unwrap(), prefix);
    let rows = join_adoption(&registry, "org.example/pkg", SourceKind::Package, &facts).unwrap();
    let row = rows.iter().find(|r| r.address == address).unwrap();
    assert_eq!(row.adoption, AdoptionObservation::Recorded(status));
    assert_eq!(row.authored_status, None);
}

const SESSION: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title id=\"session\">Session</title>\n",
    "  <Idle_timeout title=\"Idle timeout\" kind=\"req\" key=\"Idle timeout\">\n",
    "    <p><IDLE-LIMIT fact=\"true\" status=\"spec/done\">Fifteen minutes.</IDLE-LIMIT></p>\n",
    "    <Idle_timeout-s-Active_session_is_kept title=\"Active session is kept\" kind=\"scenario\">\n",
    "      <p>WHEN a request arrives THEN the session stays open.</p>\n",
    "    </Idle_timeout-s-Active_session_is_kept>\n",
    "  </Idle_timeout>\n",
    "  <Least_privilege title=\"Least privilege\" kind=\"principle\">\n",
    "    <status stage=\"impl\" state=\"done\"/>\n",
    "    <p>Grant only what a task needs.</p>\n",
    "  </Least_privilege>\n",
    "  <Storage title=\"Storage\" kind=\"design\">\n",
    "    <p>Sessions live in memory.</p>\n",
    "  </Storage>\n",
    "  <Notes title=\"Notes\">\n",
    "    <p>Plain notes.</p>\n",
    "  </Notes>\n",
    "</spec>\n",
);
