//! Change directories of the recipe openspec/2.2 (PROP-082 section 4).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#CHANGE-DISCOVERY");

use vibe_core::manifest::change::ChangeDocumentRole;
use vibe_dialect::{LoweredWorkItem, RoleFile, Severity, SourceFile, SourceTree, Space, recipe};

fn tree(files: &[(&str, &[u8])]) -> SourceTree {
    SourceTree {
        files: files
            .iter()
            .map(|&(path, bytes)| SourceFile {
                path: path.into(),
                bytes: bytes.into(),
            })
            .collect(),
    }
}

const TASKS: &str = "# Tasks\n\n## 1. Storage\n- [ ] 1.1 Add the table\n- [x] 1.2 Write the migration\n* [X] 1.3 Uppercase mark\n\n## Phase\ttwo\n1. [~] Partial work\n2) [ ] Numbered with a parenthesis\n- [](not a task) an empty box followed by a link\n- [ ](link) a blank box followed by a link\n- [x](link) a marked box followed by a link\n1234567890. [ ] too many digits\n-[ ]no spaces\n```\n- [ ] inside a fence still counts\n```\n## Release ##\n+ [ ] Ship it\n";

#[test]
fn open_changes_with_roles_metadata_and_work_items() {
    let input = tree(&[
        (
            "changes/add-remember-me/proposal.md",
            b"# Proposal\n\nWhy.\n",
        ),
        ("changes/add-remember-me/design.md", b"# Design\n"),
        ("changes/add-remember-me/tasks.md", TASKS.as_bytes()),
        (
            "changes/add-remember-me/.openspec.yaml",
            b"schema: my-flow\nretire_capabilities: true   \nskip_specs: false\n",
        ),
        ("changes/Bad Name/proposal.md", b"x\n"),
        ("changes/team/feature-a/proposal.md", b"x\n"),
        ("changes/.hidden/proposal.md", b"x\n"),
        ("changes/empty-ish/notes.txt", b"x\n"),
        (
            "config.yaml",
            b"store: ../other\nreferences:\n  - x\nschema: \"spec-driven\"\n",
        ),
    ]);
    let lowered = recipe("openspec", "2.2").unwrap().lower(&input);
    assert_eq!(lowered.changes.len(), 2);
    let add = &lowered.changes[0];
    let empty = &lowered.changes[1];
    for (change, name) in [(add, "add-remember-me"), (empty, "empty-ish")] {
        assert_eq!(change.name, name);
        assert_eq!(change.directory, format!("changes/{name}"));
        assert_eq!(change.space, Space::Change);
        assert!(change.operations.is_empty() && change.questions.is_empty());
    }
    assert!(empty.roles.is_empty() && empty.work_items.is_empty());
    assert_eq!(
        add.roles,
        [
            ("proposal.md", ChangeDocumentRole::Intent),
            ("design.md", ChangeDocumentRole::Refinement),
            ("tasks.md", ChangeDocumentRole::Work)
        ]
        .map(|(name, role)| RoleFile {
            path: format!("changes/add-remember-me/{name}"),
            role
        })
    );
    let storage = Some("1. Storage");
    let path = "changes/add-remember-me/tasks.md";
    assert_eq!(
        add.work_items
            .iter()
            .map(|item: &LoweredWorkItem| {
                assert!(!item.parallel && item.serves.is_empty());
                assert_eq!(item.source, path);
                (
                    item.id.as_str(),
                    item.group.as_deref(),
                    item.checked,
                    item.line,
                )
            })
            .collect::<Vec<_>>(),
        [
            ("work-t1", storage, false, 4),
            ("work-t2", storage, true, 5),
            ("work-t3", storage, true, 6),
            ("work-t4", None, false, 9),
            ("work-t5", None, false, 10),
            ("work-t6", None, false, 12),
            ("work-t7", None, false, 15),
            ("work-t8", None, false, 17),
            ("work-t9", Some("Release"), false, 20)
        ]
    );
    let metadata = "changes/add-remember-me/.openspec.yaml";
    let store = "`config.yaml` points to another OpenSpec store or to references; vibe reads only the declared directory";
    let warnings: Vec<_> = lowered
        .diagnostics
        .iter()
        .map(|d| {
            assert_eq!(d.code, "unsupported-construct");
            assert_eq!(d.end_line, d.start_line);
            (
                d.file.as_deref().unwrap(),
                d.severity,
                d.start_line,
                d.message.as_str(),
            )
        })
        .collect();
    use Severity::{Error, Warning};
    assert_eq!(
        warnings,
        [
            (
                "changes/Bad Name",
                Error,
                None,
                "the change directory `changes/Bad Name` has a name that cannot be part of a document path, so it is not read"
            ),
            (
                metadata,
                Warning,
                Some(1),
                "change `add-remember-me` uses the OpenSpec schema `my-flow`; vibe reads its delta specs but knows no process for it"
            ),
            (
                metadata,
                Warning,
                Some(2),
                "change `add-remember-me` sets retire_capabilities; vibe never deletes a capability spec"
            ),
            (
                path,
                Warning,
                Some(8),
                "this heading gives the task lines below it no group, because its text is empty or holds a control character"
            ),
            (
                "changes/team",
                Error,
                None,
                "`changes/team` holds nested changes, which this edition does not read"
            ),
            ("config.yaml", Warning, Some(1), store),
            ("config.yaml", Warning, Some(2), store)
        ]
    );
}

#[test]
fn task_markers() {
    use vibe_dialect::openspec::change::tasks::task_marker;
    for s in [
        "- [ ] a",
        "10. [ ] a",
        "-  [ ]  a",
        "- [ ](link)",
        "999999999) []",
    ] {
        assert_eq!(task_marker(s), Some(None), "{s}");
    }
    for s in ["- [x] a", "- [ x ] a"] {
        assert_eq!(task_marker(s), Some(Some('x')), "{s}");
    }
    assert_eq!(task_marker("+ [✓]"), Some(Some('✓')));
    for s in [
        "- [xx] a",
        "- [x](l) a",
        "- [](l) a",
        "1234567890. [ ] a",
        "[ ] a",
        "- a",
        "+ [X][label]",
    ] {
        assert_eq!(task_marker(s), None, "{s}");
    }
}

#[test]
fn unreadable_metadata_falls_back_to_config_and_tasks_keep_their_role() {
    let input = tree(&[
        ("config.yaml", b" schema: ignored\nschema: 'custom'\n"),
        ("changes/a/.openspec.yaml", &[0xff]),
        ("changes/a/tasks.md", &[0xfe]),
        ("changes/b/.openspec.yaml", b"schema: \"spec-driven\"\n"),
        ("changes/archive/old/tasks.md", &[0xff]),
    ]);
    let result = recipe("openspec", "2.2").unwrap().lower(&input);
    assert_eq!(
        result
            .changes
            .iter()
            .map(|c| (c.space, c.name.as_str()))
            .collect::<Vec<_>>(),
        [
            (Space::Change, "a"),
            (Space::Closed, "old"),
            (Space::Change, "b")
        ]
    );
    assert_eq!(result.changes[0].roles.len(), 1);
    assert!(result.changes[0].work_items.is_empty());
    assert_eq!(result.diagnostics.len(), 3);
    for (d, path) in result
        .diagnostics
        .iter()
        .zip(["changes/a/.openspec.yaml", "changes/a/tasks.md"])
    {
        assert_eq!(d.file.as_deref(), Some(path));
        assert_eq!(
            (d.severity, d.start_line, d.end_line),
            (Severity::Error, None, None)
        );
        assert_eq!(d.message, "this file is not valid UTF-8, so it is not read");
    }
    let d = &result.diagnostics[2];
    assert_eq!(d.file.as_deref(), Some("config.yaml"));
    assert_eq!((d.severity, d.start_line), (Severity::Warning, Some(2)));
    assert_eq!(
        d.message,
        "change `a` uses the OpenSpec schema `custom`; vibe reads its delta specs but knows no process for it"
    );
}
