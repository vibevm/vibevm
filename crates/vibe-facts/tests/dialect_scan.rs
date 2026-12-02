//! The dialect branch of the source scan (PROP-081 #SOURCE-SCAN-DIALECT-BRANCH).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#SOURCE-SCAN-DIALECT-BRANCH");

use std::fs;
use std::path::Path;

use vibe_facts::{AuthoredSourceObservation, SourceKind, UnitSpace, observe_authored_source};

const SPEC: &str = "# Session\n\n## Purpose\n\nSessions keep a signed-in user recognised between requests for a limited time.\n\n## Requirements\n\n### Requirement: Idle timeout\n\nThe system SHALL end a session after 15 minutes without activity.\n\n#### Scenario: Active session is kept\n\n- **WHEN** a request arrives within 15 minutes\n- **THEN** the session stays open\n";

const ROW: &str = "\n[[project.sources]]\ndirectory = 'openspec'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '2.2'\nmount = 'openspec'\n";

const NATIVE: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <title id=\"root\">Rules</title>\n  <p><RULE fact=\"true\" status=\"spec/done\">One native rule.</RULE></p>\n</spec>\n";

const STALE: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <title id=\"root\">Stale</title>\n  <section id=\"Stale\" title=\"Stale\" kind=\"req\" key=\"Stale\">\n    <p>The system SHALL be stale.</p>\n  </section>\n</spec>\n";

fn write(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

fn project(manifest_extra: &str) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    write(
        root.path(),
        "vibe.toml",
        &format!(
            "[project]\ngroup = 'org.acme'\nname = 'auth'\nversion = '1.0.0'\n{manifest_extra}"
        ),
    );
    write(root.path(), "openspec/specs/session/spec.md", SPEC);
    write(root.path(), "vibevm/vibespecs/common/RULES.xml", NATIVE);
    write(root.path(), "vibevm/vibespecs/openspec/session.xml", STALE);
    write(
        root.path(),
        "vibevm/vibespecs/openspec/LOWERED.toml",
        "schema = 1\nrecipe = \"openspec/2.2#1\"\nconverter_recipe = \"specdoc/4\"\nsource_directory = \"openspec\"\n",
    );
    root
}

fn available(root: &Path, kind: SourceKind) -> AuthoredSourceObservation {
    let observed = observe_authored_source(root, "org.acme/auth", kind).unwrap();
    assert!(
        matches!(observed, AuthoredSourceObservation::Available { .. }),
        "{observed:?}"
    );
    observed
}

fn assert_lowered(observed: &AuthoredSourceObservation) {
    let AuthoredSourceObservation::Available {
        facts,
        documents,
        units,
        ..
    } = observed
    else {
        unreachable!()
    };
    let addresses: Vec<&str> = facts.iter().map(|fact| fact.address.as_str()).collect();
    assert!(
        addresses.contains(&"spec://org.acme/auth/openspec/session#Idle_timeout"),
        "{addresses:?}"
    );
    assert!(
        addresses.contains(&"spec://org.acme/auth/common/RULES#RULE"),
        "{addresses:?}"
    );
    assert!(
        !addresses.iter().any(|address| address.ends_with("#Stale")),
        "{addresses:?}"
    );
    let witnessed: Vec<&str> = documents
        .iter()
        .map(|witness| witness.path.as_str())
        .collect();
    assert!(
        witnessed.contains(&"openspec/specs/session/spec.md"),
        "{witnessed:?}"
    );
    assert!(
        !witnessed
            .iter()
            .any(|path| path.starts_with("vibevm/vibespecs/openspec/")),
        "{witnessed:?}"
    );
    let scenario = units
        .iter()
        .find(|unit| {
            unit.address
                == "spec://org.acme/auth/openspec/session#Idle_timeout-s-Active_session_is_kept"
        })
        .unwrap();
    assert_eq!(scenario.space, UnitSpace::Baseline);
}

#[test]
fn the_legacy_route_lowers_the_dialect_row_and_skips_the_mirror() {
    let root = project(ROW);
    assert_lowered(&available(root.path(), SourceKind::Host));
}

#[test]
fn the_declared_host_route_lowers_the_dialect_row_too() {
    let declared = format!(
        "{ROW}\n[[project.sources]]\ndirectory = 'vibevm/vibespecs/common'\nmedia = 'application/xml'\ninterpretation = 'vibe-spec'\nrole = 'spec'\nloading = 'scan'\n"
    );
    let root = project(&declared);
    assert_lowered(&available(root.path(), SourceKind::Host));
}

#[test]
fn an_edition_no_recipe_reads_fails_the_observation() {
    let root = project(&ROW.replace("'2.2'", "'9.9'"));
    let error = observe_authored_source(root.path(), "org.acme/auth", SourceKind::Host)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("unsupported-edition: the source row for `openspec` names the dialect edition `openspec/9.9`, which this vibe does not read"),
        "{error}"
    );
}

#[test]
fn a_package_root_reads_its_lowered_documents_without_lowering() {
    let root = tempfile::tempdir().unwrap();
    write(
        root.path(),
        "vibe.toml",
        &format!(
            "[package]\nname = 'auth'\ngroup = 'org.acme'\nkind = 'flow'\nversion = '1.0.0'\n{}",
            ROW.replace("[[project.sources]]", "[[package.sources]]")
        ),
    );
    write(root.path(), "vibevm/vibespecs/openspec/session.xml", STALE);
    let AuthoredSourceObservation::Available { facts, .. } =
        available(root.path(), SourceKind::Package)
    else {
        unreachable!()
    };
    let addresses: Vec<&str> = facts.iter().map(|fact| fact.address.as_str()).collect();
    assert_eq!(addresses, ["spec://org.acme/auth/openspec/session#Stale"]);
}
