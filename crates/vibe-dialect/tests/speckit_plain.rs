//! Plan, contracts, tasks and every other Markdown file of a feature become
//! plain documents (PROP-083 section 7).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#PLAIN-DOCUMENT-FORM");

use vibe_dialect::{Lowered, LoweredDocument, SourceFile, SourceTree, Space, recipe};

const PLAN: &str = concat!(
    "# Implementation Plan: Remember me\n",
    "\n",
    "## Summary\n",
    "\n",
    "Keep a signed cookie. [NEEDS CLARIFICATION: cookie lifetime]\n",
    "\n",
    "### Technical Context\n",
    "\n",
    "**Language/Version**: Rust 1.93\n",
    "\n",
    "#### Storage\n",
    "\n",
    "- **FR-001**: not a requirement here.\n",
    "\n",
    "###### Deep\n",
    "\n",
    "---\n",
    "\n",
    "Done.\n",
);

const PLAN_XML: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title>Implementation Plan: Remember me</title>\n",
    "  <section title=\"Summary\">\n",
    "    <p>Keep a signed cookie. [NEEDS CLARIFICATION: cookie lifetime]</p>\n",
    "    <section title=\"Technical Context\">\n",
    "      <p>**Language/Version**: Rust 1.93</p>\n",
    "      <section title=\"Storage\">\n",
    "        <list ordered=\"false\">\n",
    "          <item>**FR-001**: not a requirement here.</item>\n",
    "        </list>\n",
    "        <section title=\"Deep\">\n",
    "          <p>Done.</p>\n",
    "        </section>\n",
    "      </section>\n",
    "    </section>\n",
    "  </section>\n",
    "</spec>\n",
);

const CONTRACT_XML: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title>session-api</title>\n",
    "  <section title=\"GET /session\">\n",
    "    <p>Returns the session.</p>\n",
    "  </section>\n",
    "</spec>\n",
);

const TASKS: &str = concat!(
    "---\n",
    "description: \"Task list\"\n",
    "---\n",
    "\n",
    "# Tasks: Remember me\n",
    "\n",
    "- [ ] T001 Create the project\n",
);

const TASKS_XML: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title>Tasks: Remember me</title>\n",
    "  <fence lang=\"yaml\">description: \"Task list\"</fence>\n",
    "  <list ordered=\"false\">\n",
    "    <item>[ ] T001 Create the project</item>\n",
    "  </list>\n",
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

#[test]
fn every_other_markdown_file_of_a_feature_is_a_plain_document() {
    let lowered = lower(&[
        ("specs/007-remember-me/plan.md", PLAN),
        (
            "specs/007-remember-me/contracts/session-api.md",
            "## GET /session\n\nReturns the session.\n",
        ),
        ("specs/007-remember-me/tasks.md", TASKS),
    ]);
    let paths: Vec<&str> = lowered
        .documents
        .iter()
        .map(|document| document.path.as_str())
        .collect();
    assert_eq!(
        paths,
        vec![
            "007-remember-me/contracts/session-api",
            "007-remember-me/plan",
            "007-remember-me/tasks",
        ]
    );
    for document in &lowered.documents {
        assert_eq!(document.space, Space::Change);
        assert_eq!(document.change.as_deref(), Some("007-remember-me"));
        assert!(document.units.is_empty());
    }
    assert_eq!(
        lowered.documents[0].source,
        "specs/007-remember-me/contracts/session-api.md"
    );
    assert_eq!(xml(&lowered.documents[0]), CONTRACT_XML);
    assert_eq!(xml(&lowered.documents[1]), PLAN_XML);
    assert_eq!(xml(&lowered.documents[2]), TASKS_XML);
    assert!(lowered.diagnostics.is_empty());
}

#[test]
fn a_plain_document_without_text_has_the_title_of_its_path() {
    let lowered = lower(&[("specs/007-remember-me/checklists/requirements.md", "")]);
    assert_eq!(lowered.documents.len(), 1);
    assert_eq!(
        lowered.documents[0].path,
        "007-remember-me/checklists/requirements"
    );
    assert_eq!(
        xml(&lowered.documents[0]),
        concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
            "  <title>requirements</title>\n",
            "</spec>\n",
        )
    );
}
