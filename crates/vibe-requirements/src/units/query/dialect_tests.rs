//! The units report shows where a dialect unit came from and what lowering
//! reported (PROP-081 #UNITS-FROM-DIALECT-SOURCES, PROP-078 #UNITS-REPORT-ORIGIN).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#UNITS-FROM-DIALECT-SOURCES");

use std::fs;
use std::path::Path;

use vibe_core::manifest::SpecFormat;
use vibe_core::{ContentHash, Group};
use vibe_dialect::diagnostic::{LOWERED_STALE, NO_SCENARIO, SHORT_PURPOSE};
use vibe_workspace::vibedeps::{
    CopyMode, materialise_with_spec_format, read_slot_record, sha256_bytes, slot_abs_path,
    write_slot_record,
};

use crate::tests_query::{project, write_lock};
use crate::units::{UnitOrigin, UnitsContext, UnitsQuery, UnitsReport, units_query};

const SESSION: &str = "# Session\n\n## Purpose\n\nSessions keep a signed-in user recognised between requests for a limited time.\n\n## Requirements\n\n### Requirement: Idle timeout\n\nThe system SHALL end a session after 15 minutes without activity.\n\n#### Scenario: Active session is kept\n\n- **WHEN** a request arrives within 15 minutes\n- **THEN** the session stays open\n";

const TOKENS: &str = "# Tokens\n\n## Purpose\n\nTokens expire.\n\n## Requirements\n\n### Requirement: Expiry\n\nThe system SHALL expire a token after one hour.\n";

const HOST: &str = "[project]\ngroup = \"org.example\"\nname = \"demo\"\nversion = \"0.1.0\"\n";

fn row(table: &str) -> String {
    format!(
        "\n[[{table}.sources]]\ndirectory = 'openspec'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '2.2'\nmount = 'openspec'\n"
    )
}

fn write(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

fn dialect_files(root: &Path) {
    write(root, "openspec/specs/session/spec.md", SESSION);
    write(root, "openspec/specs/tokens/spec.md", TOKENS);
}

fn report(root: &Path, format: Option<SpecFormat>) -> UnitsReport {
    units_query(
        &UnitsQuery::default(),
        &UnitsContext {
            selected_root: root.to_path_buf(),
            observed_at: "2026-01-01T00:00:00Z".parse().unwrap(),
            materialized_format: format,
        },
    )
    .unwrap()
}

fn origin_of(report: &UnitsReport, address: &str) -> Option<UnitOrigin> {
    report
        .units
        .iter()
        .find(|unit| unit.address == address)
        .unwrap_or_else(|| panic!("{address}"))
        .origin
        .clone()
}

fn session_origin(start_line: u32, end_line: u32) -> Option<UnitOrigin> {
    Some(UnitOrigin {
        dialect: "openspec".into(),
        edition: "2.2".into(),
        file: "openspec/specs/session/spec.md".into(),
        start_line,
        end_line,
    })
}

#[test]
fn host_units_show_their_origin_and_the_report_shows_the_lowering_diagnostics() {
    let root = project("# Rules\n\n@fact:A a.\n");
    fs::write(
        root.path().join("vibe.toml"),
        format!("{HOST}{}", row("project")),
    )
    .unwrap();
    dialect_files(root.path());
    let report = report(root.path(), None);
    assert_eq!(
        origin_of(
            &report,
            "spec://org.example/demo/openspec/session#Idle_timeout"
        ),
        session_origin(9, 16)
    );
    assert_eq!(
        origin_of(
            &report,
            "spec://org.example/demo/openspec/session#Idle_timeout-s-Active_session_is_kept"
        ),
        session_origin(13, 16)
    );
    let found: Vec<(&str, Option<&str>)> = report
        .diagnostics
        .iter()
        .map(|diagnostic| (diagnostic.code, diagnostic.file.as_deref()))
        .collect();
    assert!(
        found.contains(&(SHORT_PURPOSE, Some("openspec/specs/tokens/spec.md"))),
        "{found:?}"
    );
    assert!(
        found.contains(&(NO_SCENARIO, Some("openspec/specs/tokens/spec.md"))),
        "{found:?}"
    );
    let json = serde_json::to_string(&report).unwrap();
    assert!(
        json.contains("\"origin\":{\"dialect\":\"openspec\",\"edition\":\"2.2\",\"file\":\"openspec/specs/session/spec.md\",\"start_line\":9,\"end_line\":16}"),
        "{json}"
    );
}

#[test]
fn an_installed_slot_shows_its_origins_and_a_stale_tree_one_warning() {
    let root = project("# Rules\n\n@fact:A a.\n");
    let source = tempfile::tempdir().unwrap();
    write(
        source.path(),
        "vibe.toml",
        &format!(
            "[package]\nkind = 'feat'\ngroup = 'org.example'\nname = 'pkg'\nversion = '1.0.0'\n{}\n[[package.sources]]\nfile = 'vibevm/vibespecs/common/A.xml'\nmedia = 'application/xml'\ninterpretation = 'vibe-spec'\nrole = 'spec'\nloading = 'scan'\n",
            row("package")
        ),
    );
    write(
        source.path(),
        "vibevm/vibespecs/common/A.xml",
        "<spec xmlns=\"https://vibevm.org/spec/1\"/>\n",
    );
    dialect_files(source.path());
    let group = Group::parse("org.example").unwrap();
    let version = "1.0.0".parse().unwrap();
    materialise_with_spec_format(
        root.path(),
        &group,
        "pkg",
        &version,
        source.path(),
        CopyMode::Copy,
        SpecFormat::Xml,
        &ContentHash::from_validated(format!("sha256:{}", "a".repeat(64))),
    )
    .unwrap();
    write_lock(root.path(), false);
    let address = "spec://org.example/pkg/openspec/session#Idle_timeout";
    let current = report(root.path(), Some(SpecFormat::Xml));
    assert_eq!(origin_of(&current, address), session_origin(9, 16));
    let unit = current
        .units
        .iter()
        .find(|unit| unit.address == address)
        .unwrap();
    assert_eq!(unit.source.kind, "package");
    assert_eq!(unit.source.package, "org.example/pkg");
    assert!(current.diagnostics.is_empty(), "{:?}", current.diagnostics);

    let slot = slot_abs_path(root.path(), &group, "pkg", &version);
    let tree = slot.join("vibevm/vibespecs/openspec/LOWERED.toml");
    let id = vibe_dialect::recipe("openspec", "2.2")
        .unwrap()
        .id()
        .to_string();
    let text = fs::read_to_string(&tree).unwrap();
    assert!(text.contains(&format!("recipe = \"{id}\"")), "{text}");
    let stale = text.replace(
        &format!("recipe = \"{id}\""),
        "recipe = \"openspec/2.2#99\"",
    );
    fs::write(&tree, &stale).unwrap();
    let mut record = read_slot_record(&slot).unwrap();
    for row in &mut record.files {
        if row.path == "vibevm/vibespecs/openspec/LOWERED.toml" {
            row.sha256 = sha256_bytes(stale.as_bytes());
        }
    }
    write_slot_record(&slot, &record).unwrap();
    let stale_report = report(root.path(), Some(SpecFormat::Xml));
    let warnings: Vec<(&str, &str)> = stale_report
        .diagnostics
        .iter()
        .map(|diagnostic| (diagnostic.code, diagnostic.message.as_str()))
        .collect();
    assert_eq!(
        warnings,
        [(
            LOWERED_STALE,
            "the lowered tree `openspec` of `org.example/pkg` was produced by `openspec/2.2#99`; run `vibe install` to derive it again"
        )]
    );
    assert_eq!(origin_of(&stale_report, address), session_origin(9, 16));
    assert_ne!(
        stale_report.observation.observation_id,
        current.observation.observation_id
    );
}
