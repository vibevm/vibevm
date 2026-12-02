//! Functional requirements and success criteria with continuation lines and
//! relation trailers (PROP-083 section 4).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#FUNCTIONAL-REQUIREMENT-ITEM");

use vibe_dialect::{
    Diagnostic, Lowered, LoweredDocument, Severity, SourceFile, SourceTree, recipe,
};

const SOURCE: &str = "specs/003-export/spec.md";

const SPEC: &str = concat!(
    "# Feature Specification: Export\n",
    "\n",
    "## Requirements *(mandatory)*\n",
    "\n",
    "### Functional Requirements\n",
    "\n",
    "- **FR-001**: System MUST export a report as CSV.\n",
    "  It MUST name the file after the report.\n",
    "\n",
    "  A PDF export MUST carry page numbers. [refines spec://org.acme/reports/openspec/export#Report_formats] [serves spec://org.acme/reports/speckit/001-goals/spec#SC-002]\n",
    "\n",
    "Text between the items.\n",
    "\n",
    "- **FR-002**: System SHALL keep the export for 7 days.\n",
    "- **FR-001**: System MUST NOT count twice.\n",
    "- **FR-01**: System MUST reject a short id.\n",
    "\n",
    "## Success Criteria *(mandatory)*\n",
    "\n",
    "- **SC-001**: Exports finish within 10 seconds.\n",
    "\n",
    "### Measurable Outcomes\n",
    "\n",
    "- **SC-002**: 95% of exports open without errors. [references spec://org.acme/reports/speckit/001-goals/spec#SC-001]\n",
);

const SPEC_XML: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title>Export</title>\n",
    "  <section title=\"Requirements *(mandatory)*\">\n",
    "    <section title=\"Functional Requirements\">\n",
    "      <p>Text between the items.</p>\n",
    "      <list ordered=\"false\">\n",
    "        <item>**FR-001**: System MUST NOT count twice.</item>\n",
    "        <item>**FR-01**: System MUST reject a short id.</item>\n",
    "      </list>\n",
    "      <FR-001 title=\"FR-001\" kind=\"req\" key=\"FR-001\" label=\"speckit:functional-requirement\">\n",
    "        <relates verb=\"refines\" ref=\"spec://org.acme/reports/openspec/export#Report_formats\"/>\n",
    "        <relates verb=\"serves\" ref=\"spec://org.acme/reports/speckit/001-goals/spec#SC-002\"/>\n",
    "        <p>System MUST export a report as CSV.\n",
    "It MUST name the file after the report.</p>\n",
    "        <p>A PDF export MUST carry page numbers.</p>\n",
    "      </FR-001>\n",
    "      <FR-002 title=\"FR-002\" kind=\"req\" key=\"FR-002\" label=\"speckit:functional-requirement\">\n",
    "        <p>System SHALL keep the export for 7 days.</p>\n",
    "      </FR-002>\n",
    "    </section>\n",
    "  </section>\n",
    "  <section title=\"Success Criteria *(mandatory)*\">\n",
    "    <SC-001 title=\"SC-001\" kind=\"req\" key=\"SC-001\" label=\"speckit:success-criterion\">\n",
    "      <p>Exports finish within 10 seconds.</p>\n",
    "    </SC-001>\n",
    "    <section title=\"Measurable Outcomes\">\n",
    "      <SC-002 title=\"SC-002\" kind=\"req\" key=\"SC-002\" label=\"speckit:success-criterion\">\n",
    "        <relates verb=\"references\" ref=\"spec://org.acme/reports/speckit/001-goals/spec#SC-001\"/>\n",
    "        <p>95% of exports open without errors.</p>\n",
    "      </SC-002>\n",
    "    </section>\n",
    "  </section>\n",
    "</spec>\n",
);

const BOTH: &str = concat!(
    "## Success Criteria\n",
    "\n",
    "### Functional Requirements\n",
    "\n",
    "- **FR-001**: System MUST log.\n",
    "\tEvery event MUST carry a time.\n",
    "- **SC-001**: Logs are complete.\n",
);

const BOTH_XML: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title>005-log</title>\n",
    "  <section title=\"Success Criteria\">\n",
    "    <section title=\"Functional Requirements\">\n",
    "      <FR-001 title=\"FR-001\" kind=\"req\" key=\"FR-001\" label=\"speckit:functional-requirement\">\n",
    "        <p>System MUST log.\n",
    "Every event MUST carry a time.</p>\n",
    "      </FR-001>\n",
    "      <SC-001 title=\"SC-001\" kind=\"req\" key=\"SC-001\" label=\"speckit:success-criterion\">\n",
    "        <p>Logs are complete.</p>\n",
    "      </SC-001>\n",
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

fn units(document: &LoweredDocument) -> Vec<(&str, u32, u32)> {
    document
        .units
        .iter()
        .map(|unit| (unit.id.as_str(), unit.start_line, unit.end_line))
        .collect()
}

fn error(code: &'static str, line: u32, message: &str) -> Diagnostic {
    Diagnostic {
        severity: Severity::Error,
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
fn requirement_and_criterion_items_become_units_with_relations() {
    let lowered = lower(&[(SOURCE, SPEC)]);
    let spec = only_document(&lowered);
    assert_eq!(xml(spec), SPEC_XML);
    assert_eq!(
        units(spec),
        vec![
            ("FR-001", 7, 10),
            ("FR-002", 14, 14),
            ("SC-001", 20, 20),
            ("SC-002", 24, 24)
        ]
    );
    assert_eq!(
        lowered.diagnostics,
        vec![
            error(
                "duplicate-key",
                15,
                "`FR-001` at line 15 repeats `FR-001` of line 7; only line 7 counts"
            ),
            error(
                "invalid-key",
                16,
                "`FR-01` at line 16 is not a valid functional requirement id: the form is FR- followed by at least three digits"
            ),
        ]
    );
}

#[test]
fn a_requirements_section_inside_success_criteria_reads_both_items() {
    let lowered = lower(&[("specs/005-log/spec.md", BOTH)]);
    let spec = only_document(&lowered);
    assert_eq!(xml(spec), BOTH_XML);
    assert_eq!(units(spec), vec![("FR-001", 5, 6), ("SC-001", 7, 7)]);
    assert!(lowered.diagnostics.is_empty());
}

#[test]
fn a_trailer_whose_address_breaks_the_address_form_stays_text() {
    let lowered = lower(&[(
        "specs/006-form/spec.md",
        "### Functional Requirements\n\n- **FR-001**: System MUST log. [refines spec://org.acme/a/openspec/s#Kept] [refines spec://org.acme/a/openspec/s#9-not-an-anchor]\n",
    )]);
    let spec = only_document(&lowered);
    assert_eq!(
        xml(spec),
        concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
            "  <title>006-form</title>\n",
            "  <section title=\"Functional Requirements\">\n",
            "    <FR-001 title=\"FR-001\" kind=\"req\" key=\"FR-001\" label=\"speckit:functional-requirement\">\n",
            "      <p>System MUST log. [refines spec://org.acme/a/openspec/s#Kept] [refines spec://org.acme/a/openspec/s#9-not-an-anchor]</p>\n",
            "    </FR-001>\n",
            "  </section>\n",
            "</spec>\n",
        )
    );
    assert_eq!(units(spec), vec![("FR-001", 3, 3)]);
}
