//! User stories and their acceptance scenarios (PROP-083 section 4).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#USER-STORY-HEADER");

use std::collections::BTreeMap;

use vibe_dialect::{
    Diagnostic, Lowered, LoweredDocument, Severity, SourceFile, SourceTree, recipe,
};

const SOURCE: &str = "specs/007-remember-me/spec.md";

const SPEC: &str = concat!(
    "# Feature Specification: Remember me\n",
    "\n",
    "## User Scenarios & Testing *(mandatory)*\n",
    "\n",
    "### User Story 1 - Stay signed in (Priority: P1)\n",
    "\n",
    "A returning user stays signed in.\n",
    "\n",
    "**Acceptance Scenarios**:\n",
    "\n",
    "1. **Given** a remembered user, **When** they return, **Then** they are signed in.\n",
    "  The session is renewed.\n",
    "\n",
    "1. **Given** an expired session, **When** they return, **Then** they sign in again.\n",
    "\n",
    "More text of the story.\n",
    "\n",
    "**Acceptance Scenarios**:\n",
    "\n",
    "3. **Given** a shared device, **When** the user signs out, **Then** nobody is signed in.\n",
    "\n",
    "---\n",
    "\n",
    "### User Story 2 - Sign out (everywhere) (Priority: P2)\n",
    "\n",
    "A user ends every session.\n",
    "\n",
    "### User Story 01 - Leading zero (Priority: P3)\n",
    "\n",
    "### User Story 1 - Same number (Priority: P3)\n",
    "\n",
    "**Acceptance Scenarios**:\n",
    "\n",
    "1. **Given** nothing, **When** nothing, **Then** nothing.\n",
    "\n",
    "### User Story 3: Missing dash (Priority: P1)\n",
);

const SPEC_XML: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title>Remember me</title>\n",
    "  <section title=\"User Scenarios &amp; Testing *(mandatory)*\">\n",
    "    <US1 title=\"Stay signed in\" kind=\"req\" key=\"US1\" label=\"speckit:user-story\">\n",
    "      <p>A returning user stays signed in.</p>\n",
    "      <p>More text of the story.</p>\n",
    "      <US1-AC1 title=\"US1-AC1\" kind=\"scenario\" key=\"US1-AC1\">\n",
    "        <p>**Given** a remembered user, **When** they return, **Then** they are signed in.\n",
    "The session is renewed.</p>\n",
    "      </US1-AC1>\n",
    "      <US1-AC2 title=\"US1-AC2\" kind=\"scenario\" key=\"US1-AC2\">\n",
    "        <p>**Given** an expired session, **When** they return, **Then** they sign in again.</p>\n",
    "      </US1-AC2>\n",
    "      <US1-AC3 title=\"US1-AC3\" kind=\"scenario\" key=\"US1-AC3\">\n",
    "        <p>**Given** a shared device, **When** the user signs out, **Then** nobody is signed in.</p>\n",
    "      </US1-AC3>\n",
    "    </US1>\n",
    "    <US2 title=\"Sign out (everywhere)\" kind=\"req\" key=\"US2\" label=\"speckit:user-story\">\n",
    "      <p>A user ends every session.</p>\n",
    "    </US2>\n",
    "    <section title=\"User Story 01 - Leading zero (Priority: P3)\">\n",
    "    </section>\n",
    "    <section title=\"User Story 1 - Same number (Priority: P3)\">\n",
    "      <p>**Acceptance Scenarios**:</p>\n",
    "      <list ordered=\"true\">\n",
    "        <item>**Given** nothing, **When** nothing, **Then** nothing.</item>\n",
    "      </list>\n",
    "    </section>\n",
    "    <section title=\"User Story 3: Missing dash (Priority: P1)\">\n",
    "    </section>\n",
    "  </section>\n",
    "</spec>\n",
);

fn lower(files: &[(&str, &str)]) -> Lowered {
    let tree = SourceTree {
        files: files
            .iter()
            .map(|(path, text)| SourceFile {
                path: (*path).to_string(),
                bytes: text.as_bytes().to_vec(),
            })
            .collect(),
    };
    recipe("speckit", "1.4")
        .expect("speckit/1.4 is registered")
        .lower(&tree)
}

fn only_document(lowered: &Lowered) -> &LoweredDocument {
    assert_eq!(lowered.documents.len(), 1);
    &lowered.documents[0]
}

fn xml(document: &LoweredDocument) -> String {
    let written = vibe_specdoc::to_xml(&document.doc);
    assert_eq!(
        vibe_specdoc::from_xml(&written).expect("lowered XML reads back"),
        document.doc
    );
    written
}

fn diagnostic(severity: Severity, code: &'static str, line: u32, message: &str) -> Diagnostic {
    Diagnostic {
        severity,
        code,
        message: message.to_string(),
        file: Some(SOURCE.to_string()),
        start_line: Some(line),
        end_line: Some(line),
        address: None,
        fix: None,
    }
}

#[test]
fn stories_and_their_scenarios_become_units() {
    let lowered = lower(&[(SOURCE, SPEC)]);
    let spec = only_document(&lowered);
    assert_eq!(xml(spec), SPEC_XML);
    let units: Vec<(&str, u32, u32)> = spec
        .units
        .iter()
        .map(|unit| (unit.id.as_str(), unit.start_line, unit.end_line))
        .collect();
    assert_eq!(
        units,
        vec![
            ("US1", 5, 20),
            ("US1-AC1", 11, 12),
            ("US1-AC2", 14, 14),
            ("US1-AC3", 20, 20),
            ("US2", 24, 26),
        ]
    );
    let priority = |value: &str| BTreeMap::from([("priority".to_string(), value.to_string())]);
    assert_eq!(spec.units[0].attrs, priority("P1"));
    assert!(spec.units[1..4].iter().all(|unit| unit.attrs.is_empty()));
    assert_eq!(spec.units[4].attrs, priority("P2"));
    assert_eq!(
        lowered.diagnostics,
        vec![
            diagnostic(
                Severity::Error,
                "invalid-key",
                28,
                "`01` at line 28 is not a valid user story number: write it without a leading zero"
            ),
            diagnostic(
                Severity::Error,
                "ambiguous-key",
                30,
                "user story number 1 at line 30 is already used at line 5; only line 5 gives the unit `US1`"
            ),
            diagnostic(
                Severity::Warning,
                "unsupported-construct",
                36,
                "heading at line 36 starts like a user story but does not match `### User Story <N> - <title> (Priority: P<k>)`; it is not a unit"
            ),
        ]
    );
}

#[test]
fn a_story_header_may_end_with_unicode_spaces() {
    let lowered = lower(&[(
        "specs/008-wide/spec.md",
        "### User Story 4 - Wide space (Priority: P2)\u{3000}\n\nText.\n",
    )]);
    let spec = only_document(&lowered);
    assert_eq!(spec.units.len(), 1);
    assert_eq!(spec.units[0].id, "US4");
    assert_eq!(
        spec.units[0].attrs.get("priority").map(String::as_str),
        Some("P2")
    );
    assert_eq!(spec.doc.sections[0].title, "Wide space");
    assert!(lowered.diagnostics.is_empty());
}
