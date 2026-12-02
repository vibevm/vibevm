//! Origins and recipe diagnostics of the host's dialect rows
//! (PROP-081 #UNITS-FROM-DIALECT-SOURCES).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#UNITS-FROM-DIALECT-SOURCES");

use std::fs;
use std::path::Path;

use vibe_dialect::diagnostic::{NO_SCENARIO, SHORT_PURPOSE};
use vibe_dialect::{Diagnostic, SourceFile, SourceTree, recipe};
use vibe_facts::{AuthoredSourceObservation, DialectOrigin, SourceKind, observe_authored_source};

const SESSION: &str = "# Session\n\n## Purpose\n\nSessions keep a signed-in user recognised between requests for a limited time.\n\n## Requirements\n\n### Requirement: Idle timeout\n\nThe system SHALL end a session after 15 minutes without activity.\n\n#### Scenario: Active session is kept\n\n- **WHEN** a request arrives within 15 minutes\n- **THEN** the session stays open\n";

const TOKENS: &str = "# Tokens\n\n## Purpose\n\nTokens expire.\n\n## Requirements\n\n### Requirement: Expiry\n\nThe system SHALL expire a token after one hour.\n";

fn row(directory: &str) -> String {
    format!(
        "\n[[project.sources]]\ndirectory = '{directory}'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '2.2'\nmount = '{directory}'\n"
    )
}

fn write(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

/// What `openspec/2.2` reports for one declared directory, each file made a node path.
fn recipe_diagnostics(directory: &str) -> Vec<Diagnostic> {
    let tree = SourceTree {
        files: vec![
            SourceFile {
                path: "specs/session/spec.md".into(),
                bytes: SESSION.as_bytes().to_vec(),
            },
            SourceFile {
                path: "specs/tokens/spec.md".into(),
                bytes: TOKENS.as_bytes().to_vec(),
            },
        ],
    };
    recipe("openspec", "2.2")
        .unwrap()
        .lower(&tree)
        .diagnostics
        .into_iter()
        .map(|mut diagnostic| {
            diagnostic.file = diagnostic.file.map(|file| format!("{directory}/{file}"));
            diagnostic
        })
        .collect()
}

fn origin(file: &str, start_line: u32, end_line: u32) -> Option<DialectOrigin> {
    Some(DialectOrigin {
        dialect: "openspec".into(),
        edition: "2.2".into(),
        file: file.into(),
        start_line,
        end_line,
    })
}

#[test]
fn lowered_units_carry_their_origin_and_rows_report_their_diagnostics_in_order() {
    let root = tempfile::tempdir().unwrap();
    write(
        root.path(),
        "vibe.toml",
        &format!(
            "[project]\ngroup = 'org.acme'\nname = 'auth'\nversion = '1.0.0'\n{}{}",
            row("zeta"),
            row("alpha")
        ),
    );
    for directory in ["zeta", "alpha"] {
        write(
            root.path(),
            &format!("{directory}/specs/session/spec.md"),
            SESSION,
        );
        write(
            root.path(),
            &format!("{directory}/specs/tokens/spec.md"),
            TOKENS,
        );
    }
    write(
        root.path(),
        "vibevm/vibespecs/common/RULES.xml",
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <title id=\"root\">Rules</title>\n  <section id=\"Plain\" title=\"Plain\">\n    <p>Native text.</p>\n  </section>\n</spec>\n",
    );
    let observed = observe_authored_source(root.path(), "org.acme/auth", SourceKind::Host).unwrap();
    let AuthoredSourceObservation::Available {
        units, diagnostics, ..
    } = &observed
    else {
        panic!("{observed:?}")
    };
    let origin_of = |address: &str| {
        units
            .iter()
            .find(|unit| unit.address == address)
            .unwrap_or_else(|| panic!("{address}"))
            .origin
            .clone()
    };
    assert_eq!(
        origin_of("spec://org.acme/auth/zeta/session#Idle_timeout"),
        origin("zeta/specs/session/spec.md", 9, 16)
    );
    assert_eq!(
        origin_of("spec://org.acme/auth/alpha/session#Idle_timeout-s-Active_session_is_kept"),
        origin("alpha/specs/session/spec.md", 13, 16)
    );
    assert_eq!(origin_of("spec://org.acme/auth/common/RULES#Plain"), None);
    let mut expected = recipe_diagnostics("zeta");
    expected.extend(recipe_diagnostics("alpha"));
    assert_eq!(diagnostics, &expected);
    let found: Vec<(&str, Option<&str>)> = diagnostics
        .iter()
        .map(|diagnostic| (diagnostic.code, diagnostic.file.as_deref()))
        .collect();
    assert!(
        found.contains(&(SHORT_PURPOSE, Some("zeta/specs/tokens/spec.md"))),
        "{found:?}"
    );
    assert!(
        found.contains(&(NO_SCENARIO, Some("alpha/specs/tokens/spec.md"))),
        "{found:?}"
    );
}
