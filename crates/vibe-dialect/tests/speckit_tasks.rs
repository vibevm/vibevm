//! The task lines of tasks.md give the work items of the feature's change
//! (PROP-083 section 6).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#TASK-LINE");

use vibe_dialect::{
    Diagnostic, Lowered, LoweredWorkItem, Severity, SourceFile, SourceTree, UnitRef, recipe,
};

const SPEC: &str = concat!(
    "# Feature Specification: Tasks\n",
    "\n",
    "## User Scenarios & Testing *(mandatory)*\n",
    "\n",
    "### User Story 1 - Stay signed in (Priority: P1)\n",
    "\n",
    "A returning user stays signed in.\n",
);

const TASKS: &str = concat!(
    "---\n",
    "description: \"Task list\"\n",
    "---\n",
    "\n",
    "# Tasks: Remember me\n",
    "\n",
    "- [ ] T001 Create the project\n",
    "- [x] T002 [P] Add the cookie helper\n",
    "\n",
    "## Phase 3: User Story 1 - Stay signed in (Priority: P1) \u{1f3af} MVP\n",
    "\n",
    "### Implementation for User Story 1\n",
    "\n",
    "- [ ] T010 [P] [US1] Add the remember-me box\n",
    "- [X] T011 [US9] Clean old sessions\n",
    "- [ ] T010 Repeat the id\n",
    "- [ ] TXXX Placeholder task\n",
    "- [ ] T012 [US1] [P] Markers out of order\n",
    "- [ ] T013\n",
    "  - [ ] T014 Indented task\n",
    "* [ ] T015 Other bullet\n",
    "\n",
    "```text\n",
    "- [ ] T099 Inside a fence\n",
    "```\n",
);

const PHASE: &str = "Phase 3: User Story 1 - Stay signed in (Priority: P1) \u{1f3af} MVP";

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

fn item(
    feature: &str,
    id: &str,
    group: Option<&str>,
    parallel: bool,
    serves: Option<&str>,
    checked: bool,
    line: u32,
) -> LoweredWorkItem {
    LoweredWorkItem {
        id: id.to_string(),
        group: group.map(str::to_string),
        parallel,
        serves: serves
            .map(|story| UnitRef {
                document: format!("{feature}/spec"),
                id: Some(story.to_string()),
            })
            .into_iter()
            .collect(),
        checked,
        source: format!("specs/{feature}/tasks.md"),
        line,
    }
}

fn reported(
    severity: Severity,
    code: &'static str,
    file: &str,
    line: u32,
    message: &str,
) -> Diagnostic {
    Diagnostic {
        severity,
        code,
        message: message.to_string(),
        file: Some(file.to_string()),
        start_line: Some(line),
        end_line: Some(line),
        address: None,
        fix: None,
    }
}

const NEAR_MISS: &str =
    "is a checkbox line but not a task line of the form `- [ ] T<digits> [P] [US<N>] <text>`";

#[test]
fn task_lines_become_work_items_of_the_feature() {
    let lowered = lower(&[
        ("specs/005-tasks/spec.md", SPEC),
        ("specs/005-tasks/tasks.md", TASKS),
    ]);
    assert_eq!(lowered.changes.len(), 1);
    assert_eq!(
        lowered.changes[0].work_items,
        vec![
            item("005-tasks", "work-t001", None, false, None, false, 7),
            item("005-tasks", "work-t002", None, true, None, true, 8),
            item(
                "005-tasks",
                "work-t010",
                Some(PHASE),
                true,
                Some("US1"),
                false,
                14
            ),
            item(
                "005-tasks",
                "work-t011",
                Some(PHASE),
                false,
                Some("US9"),
                true,
                15
            ),
        ]
    );
    let file = "specs/005-tasks/tasks.md";
    let edition: Vec<Diagnostic> = lowered
        .diagnostics
        .into_iter()
        .filter(|diagnostic| diagnostic.code != "opaque-block")
        .collect();
    assert_eq!(
        edition,
        vec![
            reported(
                Severity::Error,
                "link-missing",
                file,
                15,
                "task `T011` serves `US9`, but feature `005-tasks` has no user story `US9`"
            ),
            reported(
                Severity::Error,
                "duplicate-key",
                file,
                16,
                "`T010` at line 16 repeats `T010` of line 14; only line 14 counts"
            ),
            reported(
                Severity::Error,
                "invalid-key",
                file,
                17,
                "`TXXX` at line 17 is not a valid task id: the form is T followed by 3 to 58 digits"
            ),
            reported(
                Severity::Warning,
                "unsupported-construct",
                file,
                18,
                &format!("line 18 {NEAR_MISS}")
            ),
            reported(
                Severity::Warning,
                "unsupported-construct",
                file,
                19,
                &format!("line 19 {NEAR_MISS}")
            ),
            reported(
                Severity::Warning,
                "unsupported-construct",
                file,
                20,
                &format!("line 20 {NEAR_MISS}")
            ),
            reported(
                Severity::Warning,
                "unsupported-construct",
                file,
                21,
                &format!("line 21 {NEAR_MISS}")
            ),
        ]
    );
    assert!(
        lowered
            .documents
            .iter()
            .any(|document| document.path == "005-tasks/tasks")
    );
}

#[test]
fn a_label_without_a_spec_keeps_its_entry_and_is_reported() {
    let lowered = lower(&[("specs/006-nospec/tasks.md", "- [ ] T001 [US1] Do it\n")]);
    assert_eq!(
        lowered.changes[0].work_items,
        vec![item(
            "006-nospec",
            "work-t001",
            None,
            false,
            Some("US1"),
            false,
            1
        )]
    );
    assert_eq!(
        lowered.diagnostics,
        vec![reported(
            Severity::Error,
            "link-missing",
            "specs/006-nospec/tasks.md",
            1,
            "task `T001` serves `US1`, but feature `006-nospec` has no user story `US1`",
        )]
    );
}
