//! The constitution is a baseline document with principle units (PROP-083 section 8).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#CONSTITUTION-DOCUMENT");

use vibe_dialect::{
    Diagnostic, Lowered, LoweredDocument, Severity, SourceFile, SourceTree, Space, recipe,
};

const SOURCE: &str = ".specify/memory/constitution.md";

const CONSTITUTION: &str = concat!(
    "# TaskFlow Constitution\n",
    "\n",
    "## Core Principles\n",
    "\n",
    "### I. Library-First\n",
    "\n",
    "Every feature starts as a library.\n",
    "\n",
    "### III. Test-First (NON-NEGOTIABLE)\n",
    "\n",
    "Tests come first.\n",
    "\n",
    "#### Rationale\n",
    "\n",
    "Tests catch errors.\n",
    "\n",
    "### [PRINCIPLE_3_NAME]\n",
    "\n",
    "### I. Library-First\n",
    "\n",
    "###  Spaced name\n",
    "\n",
    "## Governance\n",
    "\n",
    "### Amendments\n",
    "\n",
    "**Version**: 1.0.0 | **Ratified**: 2026-01-01 | **Last Amended**: 2026-11-30\n",
);

const CONSTITUTION_XML: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title>TaskFlow Constitution</title>\n",
    "  <section title=\"Core Principles\">\n",
    "    <Library-2dFirst title=\"I. Library-First\" kind=\"principle\" key=\"Library-First\">\n",
    "      <p>Every feature starts as a library.</p>\n",
    "    </Library-2dFirst>\n",
    "    <Test-2dFirst_-28NON-2dNEGOTIABLE-29 title=\"III. Test-First (NON-NEGOTIABLE)\" kind=\"principle\" key=\"Test-First (NON-NEGOTIABLE)\">\n",
    "      <p>Tests come first.</p>\n",
    "      <fence lang=\"text\">#### Rationale</fence>\n",
    "      <p>Tests catch errors.</p>\n",
    "    </Test-2dFirst_-28NON-2dNEGOTIABLE-29>\n",
    "    <x5bPRINCIPLE-5f3-5fNAME-5d title=\"[PRINCIPLE_3_NAME]\" kind=\"principle\" key=\"[PRINCIPLE_3_NAME]\">\n",
    "    </x5bPRINCIPLE-5f3-5fNAME-5d>\n",
    "    <section title=\"I. Library-First\">\n",
    "    </section>\n",
    "    <section title=\" Spaced name\">\n",
    "    </section>\n",
    "  </section>\n",
    "  <section title=\"Governance\">\n",
    "    <section title=\"Amendments\">\n",
    "      <p>**Version**: 1.0.0 | **Ratified**: 2026-01-01 | **Last Amended**: 2026-11-30</p>\n",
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

fn xml(document: &LoweredDocument) -> String {
    let written = vibe_specdoc::to_xml(&document.doc);
    assert_eq!(
        vibe_specdoc::from_xml(&written).expect("lowered XML reads back"),
        document.doc
    );
    written
}

fn reported(severity: Severity, code: &'static str, line: u32, message: &str) -> Diagnostic {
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
fn the_constitution_is_a_baseline_document_with_principles() {
    let lowered = lower(&[(SOURCE, CONSTITUTION)]);
    assert!(lowered.changes.is_empty());
    assert_eq!(lowered.documents.len(), 1);
    let constitution = &lowered.documents[0];
    assert_eq!(constitution.path, "constitution");
    assert_eq!(constitution.space, Space::Baseline);
    assert_eq!(constitution.change, None);
    assert_eq!(constitution.source, SOURCE);
    assert_eq!(xml(constitution), CONSTITUTION_XML);
    let units: Vec<(&str, u32, u32)> = constitution
        .units
        .iter()
        .map(|unit| (unit.id.as_str(), unit.start_line, unit.end_line))
        .collect();
    assert_eq!(
        units,
        vec![
            ("Library-2dFirst", 5, 7),
            ("Test-2dFirst_-28NON-2dNEGOTIABLE-29", 9, 15),
            ("x5bPRINCIPLE-5f3-5fNAME-5d", 17, 17),
        ]
    );
    assert_eq!(
        lowered.diagnostics,
        vec![
            reported(
                Severity::Info,
                "opaque-block",
                13,
                "a heading inside the body of a unit is kept verbatim as text"
            ),
            reported(
                Severity::Error,
                "duplicate-key",
                19,
                "`Library-First` at line 19 repeats `Library-First` of line 5; only line 5 counts"
            ),
            reported(
                Severity::Error,
                "invalid-key",
                21,
                "` Spaced name` at line 21 is not a valid principle name: SurroundingWhitespace"
            ),
        ]
    );
}

#[test]
fn a_constitution_without_title_line_is_titled_constitution() {
    let lowered = lower(&[(
        SOURCE,
        "## Core Principles\n\n### Simplicity\n\nKeep it small.\n",
    )]);
    let constitution = &lowered.documents[0];
    assert_eq!(
        constitution
            .doc
            .title
            .as_ref()
            .map(|title| title.text.as_str()),
        Some("Constitution")
    );
    assert_eq!(constitution.units.len(), 1);
    assert_eq!(constitution.units[0].id, "Simplicity");
    assert!(lowered.diagnostics.is_empty());
    assert!(
        lower(&[("specs/001-a/spec.md", "# A\n")])
            .documents
            .iter()
            .all(|document| document.path != "constitution")
    );
}
