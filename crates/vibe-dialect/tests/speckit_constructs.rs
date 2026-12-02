//! Construct lines stay as text fences in their section and are reported
//! (PROP-083 #CONSTRUCT-LINES and the rules that name them).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#CONSTRUCT-LINES");

use vibe_dialect::{
    Diagnostic, Lowered, LoweredDocument, Severity, SourceFile, SourceTree, recipe,
};

const SOURCE: &str = "specs/004-rules/spec.md";

const SPEC: &str = concat!(
    "# Feature Specification: Rules\n",
    "\n",
    "**Acceptance Scenarios**:\n",
    "\n",
    "## User Scenarios & Testing *(mandatory)*\n",
    "\n",
    "### User Story 1 - Story (Priority: P1)\n",
    "\n",
    "A story.\n",
    "\n",
    "**Acceptance Scenarios**:\n",
    "\n",
    "- **Given** a bullet, **When** it is read, **Then** it is no scenario.\n",
    "\n",
    "**Acceptance Scenarios**:\n",
    "\n",
    "1. **Given** a user, **When** they act, **Then** it works.\n",
    "Lazy line of the scenario.\n",
    "\n",
    "## Requirements *(mandatory)*\n",
    "\n",
    "### Functional Requirements\n",
    "\n",
    "Intro text.\n",
    "* **FR-001**: System MUST use the right bullet.\n",
    "More intro.\n",
    "\n",
    "- **FR-002**: System MUST keep the order.\n",
    "Lazy line of the requirement.\n",
    "\n",
    "- **SC-001**: Criteria do not belong here.\n",
    "\n",
    "## Notes\n",
    "\n",
    "- **FR-003**: Requirements do not belong here.\n",
);

const SPEC_XML: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title>Rules</title>\n",
    "  <fence lang=\"text\">**Acceptance Scenarios**:</fence>\n",
    "  <section title=\"User Scenarios &amp; Testing *(mandatory)*\">\n",
    "    <US1 title=\"Story\" kind=\"req\" key=\"US1\" label=\"speckit:user-story\">\n",
    "      <p>A story.</p>\n",
    "      <fence lang=\"text\">**Acceptance Scenarios**:</fence>\n",
    "      <list ordered=\"false\">\n",
    "        <item>**Given** a bullet, **When** it is read, **Then** it is no scenario.</item>\n",
    "      </list>\n",
    "      <fence lang=\"text\">Lazy line of the scenario.</fence>\n",
    "      <US1-AC1 title=\"US1-AC1\" kind=\"scenario\" key=\"US1-AC1\">\n",
    "        <p>**Given** a user, **When** they act, **Then** it works.</p>\n",
    "      </US1-AC1>\n",
    "    </US1>\n",
    "  </section>\n",
    "  <section title=\"Requirements *(mandatory)*\">\n",
    "    <section title=\"Functional Requirements\">\n",
    "      <p>Intro text.</p>\n",
    "      <fence lang=\"text\">* **FR-001**: System MUST use the right bullet.</fence>\n",
    "      <p>More intro.</p>\n",
    "      <fence lang=\"text\">Lazy line of the requirement.</fence>\n",
    "      <fence lang=\"text\">- **SC-001**: Criteria do not belong here.</fence>\n",
    "      <FR-002 title=\"FR-002\" kind=\"req\" key=\"FR-002\" label=\"speckit:functional-requirement\">\n",
    "        <p>System MUST keep the order.</p>\n",
    "      </FR-002>\n",
    "    </section>\n",
    "  </section>\n",
    "  <section title=\"Notes\">\n",
    "    <fence lang=\"text\">- **FR-003**: Requirements do not belong here.</fence>\n",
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

fn xml(document: &LoweredDocument) -> String {
    let written = vibe_specdoc::to_xml(&document.doc);
    assert_eq!(
        vibe_specdoc::from_xml(&written).expect("lowered XML reads back"),
        document.doc
    );
    written
}

fn warning(file: &str, line: u32, message: &str) -> Diagnostic {
    Diagnostic {
        severity: Severity::Warning,
        code: "unsupported-construct",
        message: message.to_string(),
        file: Some(file.to_string()),
        start_line: Some(line),
        end_line: Some(line),
        address: None,
        fix: None,
    }
}

#[test]
fn construct_lines_stay_as_text_fences_and_are_reported() {
    let lowered = lower(&[(SOURCE, SPEC)]);
    let spec = &lowered.documents[0];
    assert_eq!(xml(spec), SPEC_XML);
    let units: Vec<(&str, u32, u32)> = spec
        .units
        .iter()
        .map(|unit| (unit.id.as_str(), unit.start_line, unit.end_line))
        .collect();
    assert_eq!(
        units,
        vec![("US1", 7, 18), ("US1-AC1", 17, 17), ("FR-002", 28, 28)]
    );
    assert_eq!(
        lowered.diagnostics,
        vec![
            warning(
                SOURCE,
                3,
                "acceptance scenarios at line 3 lie outside a user story; they stay text"
            ),
            warning(
                SOURCE,
                11,
                "`**Acceptance Scenarios**:` at line 11 is not followed by a numbered item; no scenario unit is made"
            ),
            warning(
                SOURCE,
                18,
                "line 18 continues an item without indentation; indent it by two spaces to make it part of the item"
            ),
            warning(
                SOURCE,
                25,
                "line 25 looks like a requirement or criterion item but does not match `- **FR-<digits>**: <text>` or `- **SC-<digits>**: <text>`; it stays text"
            ),
            warning(
                SOURCE,
                29,
                "line 29 continues an item without indentation; indent it by two spaces to make it part of the item"
            ),
            warning(
                SOURCE,
                31,
                "line 31 is a success criterion item outside `## Success Criteria`; it stays text"
            ),
            warning(
                SOURCE,
                35,
                "line 35 is a functional requirement item outside `### Functional Requirements`; it stays text"
            ),
        ]
    );
}

#[test]
fn scenarios_under_a_reported_story_heading_are_not_reported_again() {
    let source = "specs/005-near/spec.md";
    let lowered = lower(&[(
        source,
        "### User Story 2: Near miss (Priority: P1)\n\n**Acceptance Scenarios**:\n\n1. **Given** x, **When** y, **Then** z.\n",
    )]);
    assert!(lowered.documents[0].units.is_empty());
    assert_eq!(
        lowered.diagnostics,
        vec![warning(
            source,
            1,
            "heading at line 1 starts like a user story but does not match `### User Story <N> - <title> (Priority: P<k>)`; it is not a unit",
        )]
    );
}
