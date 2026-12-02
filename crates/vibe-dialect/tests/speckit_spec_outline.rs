//! spec.md becomes the document <feature>/spec with its title, preamble
//! and outline sections (PROP-083 section 4).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#SPEC-DOCUMENT-PATH");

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
    "### Overview\n",
    "\n",
    "- What happens when the cookie expires?\n",
    "\n",
    "#### Notes\n",
    "\n",
    "## Requirements *(mandatory)*\n",
    "\n",
    "### Notes on data\n",
    "\n",
    "- **Session**: a signed-in period.\n",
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
    "    <section title=\"Overview\">\n",
    "      <list ordered=\"false\">\n",
    "        <item>What happens when the cookie expires?</item>\n",
    "      </list>\n",
    "      <fence lang=\"text\">#### Notes</fence>\n",
    "    </section>\n",
    "  </section>\n",
    "  <section title=\"Requirements *(mandatory)*\">\n",
    "    <section title=\"Notes on data\">\n",
    "      <list ordered=\"false\">\n",
    "        <item>**Session**: a signed-in period.</item>\n",
    "      </list>\n",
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
fn the_spec_becomes_a_change_document_with_preamble_and_sections() {
    let lowered = lower(&[(SOURCE, SPEC)]);
    assert_eq!(lowered.documents.len(), 1);
    let spec = document(&lowered, "007-remember-me/spec");
    assert_eq!(spec.space, Space::Change);
    assert_eq!(spec.change.as_deref(), Some("007-remember-me"));
    assert_eq!(spec.source, SOURCE);
    assert_eq!(xml(spec), SPEC_XML);
    assert!(spec.units.is_empty());
    assert_eq!(
        lowered.diagnostics,
        vec![diagnostic(
            Severity::Info,
            "opaque-block",
            20,
            "a heading inside the body of a unit is kept verbatim as text",
        )]
    );
}

#[test]
fn the_title_falls_back_to_the_feature_name() {
    let lowered = lower(&[
        ("specs/008-x/spec.md", "## A\n\ntext\n"),
        ("specs/009-y/spec.md", "# Login\n"),
    ]);
    assert_eq!(
        xml(document(&lowered, "008-x/spec")),
        concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
            "  <title>008-x</title>\n",
            "  <section title=\"A\">\n",
            "    <p>text</p>\n",
            "  </section>\n",
            "</spec>\n",
        )
    );
    assert_eq!(
        xml(document(&lowered, "009-y/spec")),
        concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
            "  <title>Login</title>\n",
            "</spec>\n",
        )
    );
    assert!(lowered.diagnostics.is_empty());
}

#[test]
fn an_unclosed_fence_hides_a_heading_and_is_reported() {
    let source = "specs/003-z/spec.md";
    let lowered = lower(&[(source, "## A\n\n```\n### Edge Cases\n")]);
    let spec = document(&lowered, "003-z/spec");
    assert!(spec.units.is_empty());
    assert_eq!(
        xml(spec),
        concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
            "  <title>003-z</title>\n",
            "  <section title=\"A\">\n",
            "    <fence>### Edge Cases</fence>\n",
            "  </section>\n",
            "</spec>\n",
        )
    );
    assert_eq!(
        lowered.diagnostics,
        vec![Diagnostic {
            severity: Severity::Warning,
            code: "unsupported-construct",
            message: "the fence opened at line 3 is never closed; every later line of the file is its content".to_string(),
            file: Some(source.to_string()),
            start_line: Some(3),
            end_line: Some(4),
            address: None,
            fix: None,
        }]
    );
}
