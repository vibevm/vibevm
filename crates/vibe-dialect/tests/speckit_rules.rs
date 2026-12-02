//! The modal word and the invalid trailer of a requirement (PROP-083 section 10).

specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-083#RULE-REQUIREMENT-WITHOUT-MODAL-WORD"
);

use vibe_dialect::{Diagnostic, Lowered, Severity, SourceFile, SourceTree, recipe};

const SOURCE: &str = "specs/006-words/spec.md";

const SPEC: &str = concat!(
    "# Feature Specification: Words\n",
    "\n",
    "## Requirements *(mandatory)*\n",
    "\n",
    "### Functional Requirements\n",
    "\n",
    "- **FR-001**: System must keep the session.\n",
    "  It should renew it. [refines spec://org.acme/a/openspec/s#Idle_timeout]\n",
    "- **FR-002**: System MUST log in. [refines no-address] [serves spec://org.acme/a/openspec/s#X]\n",
    "- **FR-003**: Users MUSTER the courage.\n",
    "\n",
    "## Success Criteria\n",
    "\n",
    "- **SC-001**: Users may stay.\n",
);

const SPEC_XML: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title>Words</title>\n",
    "  <section title=\"Requirements *(mandatory)*\">\n",
    "    <section title=\"Functional Requirements\">\n",
    "      <FR-001 title=\"FR-001\" kind=\"req\" key=\"FR-001\" label=\"speckit:functional-requirement\">\n",
    "        <relates verb=\"refines\" ref=\"spec://org.acme/a/openspec/s#Idle_timeout\"/>\n",
    "        <p>System must keep the session.\n",
    "It should renew it.</p>\n",
    "      </FR-001>\n",
    "      <FR-002 title=\"FR-002\" kind=\"req\" key=\"FR-002\" label=\"speckit:functional-requirement\">\n",
    "        <relates verb=\"serves\" ref=\"spec://org.acme/a/openspec/s#X\"/>\n",
    "        <p>System MUST log in. [refines no-address]</p>\n",
    "      </FR-002>\n",
    "      <FR-003 title=\"FR-003\" kind=\"req\" key=\"FR-003\" label=\"speckit:functional-requirement\">\n",
    "        <p>Users MUSTER the courage.</p>\n",
    "      </FR-003>\n",
    "    </section>\n",
    "  </section>\n",
    "  <section title=\"Success Criteria\">\n",
    "    <SC-001 title=\"SC-001\" kind=\"req\" key=\"SC-001\" label=\"speckit:success-criterion\">\n",
    "      <p>Users may stay.</p>\n",
    "    </SC-001>\n",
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

fn warning(code: &'static str, start: u32, end: u32, message: &str) -> Diagnostic {
    Diagnostic {
        severity: Severity::Warning,
        code,
        message: message.to_string(),
        file: Some(SOURCE.to_string()),
        start_line: Some(start),
        end_line: Some(end),
        address: None,
        fix: None,
    }
}

#[test]
fn a_requirement_without_modal_word_and_an_invalid_trailer_are_reported() {
    let lowered = lower(&[(SOURCE, SPEC)]);
    let spec = &lowered.documents[0];
    let written = vibe_specdoc::to_xml(&spec.doc);
    assert_eq!(
        vibe_specdoc::from_xml(&written).expect("lowered XML reads back"),
        spec.doc
    );
    assert_eq!(written, SPEC_XML);
    let units: Vec<(&str, u32, u32)> = spec
        .units
        .iter()
        .map(|unit| (unit.id.as_str(), unit.start_line, unit.end_line))
        .collect();
    assert_eq!(
        units,
        vec![
            ("FR-001", 7, 8),
            ("FR-002", 9, 9),
            ("FR-003", 10, 10),
            ("SC-001", 14, 14)
        ]
    );
    assert_eq!(
        lowered.diagnostics,
        vec![
            warning(
                "no-modal-word",
                7,
                8,
                "functional requirement `FR-001` has neither MUST nor SHALL"
            ),
            warning(
                "unsupported-construct",
                9,
                9,
                "trailer `[refines no-address]` at line 9 holds no spec:// address with an anchor; it stays text"
            ),
            warning(
                "no-modal-word",
                10,
                10,
                "functional requirement `FR-003` has neither MUST nor SHALL"
            ),
        ]
    );
}

#[test]
fn a_trailer_whose_address_breaks_the_address_form_is_reported() {
    let lowered = lower(&[(
        SOURCE,
        "### Functional Requirements\n\n- **FR-001**: System MUST log. [refines spec://org.acme/a/openspec/s#9-not-an-anchor]\n",
    )]);
    assert!(
        lowered.documents[0].doc.sections[0].sections[0]
            .relations
            .is_empty()
    );
    assert_eq!(
        lowered.diagnostics,
        vec![warning(
            "unsupported-construct",
            3,
            3,
            "trailer `[refines spec://org.acme/a/openspec/s#9-not-an-anchor]` at line 3 holds no spec:// address with an anchor; it stays text",
        )]
    );
}
