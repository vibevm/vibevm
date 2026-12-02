//! The plain units Edge_Cases, Key_Entities and Assumptions of spec.md
//! (PROP-083 #KEY-ENTITIES-EDGE-CASES-ASSUMPTIONS).

specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-083#KEY-ENTITIES-EDGE-CASES-ASSUMPTIONS"
);

use vibe_dialect::{
    Diagnostic, Lowered, LoweredDocument, Severity, SourceFile, SourceTree, Space, recipe,
};

const SOURCE: &str = "specs/007-remember-me/spec.md";

const SPEC: &str = concat!(
    "---\n",
    "title: draft\n",
    "---\n",
    "# Feature Specification: Remember me\n",
    "\n",
    "**Feature Branch**: `007-remember-me`\n",
    "**Created**: 2026-11-30\n",
    "**Status**: Draft\n",
    "\n",
    "## User Scenarios & Testing *(mandatory)*\n",
    "\n",
    "Stories come first.\n",
    "\n",
    "---\n",
    "\n",
    "### Edge Cases\n",
    "\n",
    "- What happens when the cookie expires?\n",
    "\n",
    "#### Notes\n",
    "\n",
    "### Edge Cases\n",
    "\n",
    "Repeated.\n",
    "\n",
    "## Requirements *(mandatory)*\n",
    "\n",
    "### Key Entities *(include if feature involves data)*\n",
    "\n",
    "- **Session**: a signed-in period.\n",
    "\n",
    "## Assumptions\n",
    "\n",
    "- Users accept cookies.\n",
);

const SPEC_XML: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title>Remember me</title>\n",
    "  <fence lang=\"yaml\">title: draft</fence>\n",
    "  <p>**Feature Branch**: `007-remember-me`\n",
    "**Created**: 2026-11-30\n",
    "**Status**: Draft</p>\n",
    "  <section title=\"User Scenarios &amp; Testing *(mandatory)*\">\n",
    "    <p>Stories come first.</p>\n",
    "    <Edge_Cases title=\"Edge Cases\" key=\"Edge Cases\" label=\"speckit:edge-cases\">\n",
    "      <list ordered=\"false\">\n",
    "        <item>What happens when the cookie expires?</item>\n",
    "      </list>\n",
    "      <fence lang=\"text\">#### Notes</fence>\n",
    "    </Edge_Cases>\n",
    "    <section title=\"Edge Cases\">\n",
    "      <p>Repeated.</p>\n",
    "    </section>\n",
    "  </section>\n",
    "  <section title=\"Requirements *(mandatory)*\">\n",
    "    <Key_Entities title=\"Key Entities *(include if feature involves data)*\" key=\"Key Entities\" label=\"speckit:key-entities\">\n",
    "      <list ordered=\"false\">\n",
    "        <item>**Session**: a signed-in period.</item>\n",
    "      </list>\n",
    "    </Key_Entities>\n",
    "  </section>\n",
    "  <Assumptions title=\"Assumptions\" key=\"Assumptions\" label=\"speckit:assumptions\">\n",
    "    <list ordered=\"false\">\n",
    "      <item>Users accept cookies.</item>\n",
    "    </list>\n",
    "  </Assumptions>\n",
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

fn document<'a>(lowered: &'a Lowered, path: &str) -> &'a LoweredDocument {
    lowered
        .documents
        .iter()
        .find(|document| document.path == path)
        .expect("the document exists")
}

/// The XML of a lowered document, after checking that it reads back equal.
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
fn plain_units_have_keys_labels_and_line_ranges() {
    let lowered = lower(&[(SOURCE, SPEC)]);
    assert_eq!(lowered.documents.len(), 1);
    let spec = document(&lowered, "007-remember-me/spec");
    assert_eq!(spec.space, Space::Change);
    assert_eq!(spec.change.as_deref(), Some("007-remember-me"));
    assert_eq!(spec.source, SOURCE);
    assert_eq!(xml(spec), SPEC_XML);
    assert_eq!(
        units(spec),
        vec![
            ("Edge_Cases", 16, 20),
            ("Key_Entities", 28, 30),
            ("Assumptions", 32, 34)
        ]
    );
    assert!(spec.units.iter().all(|unit| unit.attrs.is_empty()));
    assert_eq!(
        lowered.diagnostics,
        vec![
            diagnostic(
                Severity::Info,
                "opaque-block",
                20,
                "a heading inside the body of a unit is kept verbatim as text"
            ),
            diagnostic(
                Severity::Error,
                "duplicate-key",
                22,
                "`Edge Cases` at line 22 repeats `Edge Cases` of line 16; only line 16 counts"
            ),
        ]
    );
}
