//! Dialect folds plan renames by title without changing native identity rules.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-RENAME");
use super::dialect_change_cases::{MANIFEST, SESSION};
use super::*;
use std::{fs, path::Path};
use vibe_core::manifest::change::{BasePin, Operation, OperationClass};
use vibe_specdoc::doc::{Section, SpecDoc};

const DOC: &str = "spec://org.acme/auth/openspec/session";
const RENAME: &str = "## RENAMED Requirements\n\n- FROM: `### Requirement: Idle timeout`\n- TO: `### Requirement: Session timeout`\n";

fn write(root: &Path, path: &str, text: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn read(files: &[(&str, &str)]) -> DialectChanges {
    let root = tempfile::tempdir().unwrap();
    write(root.path(), "vibe.toml", MANIFEST);
    for (path, text) in files {
        write(root.path(), path, text);
    }
    read_dialect_changes(&vibe_workspace::Workspace::discover_selected(root.path()).unwrap())
        .unwrap()
}

fn operation(id: &str, class: OperationClass, target: &str) -> Operation {
    Operation {
        id: id.to_string(),
        class,
        target: format!("{DOC}#{target}"),
        parent: None,
        base: BasePin::Unpinned,
        to_key: None,
        reason: None,
        heir: None,
        payload: None,
    }
}

fn rename(to_key: &str) -> Operation {
    let mut op = operation("op-rename-1", OperationClass::Rename, "Idle_timeout");
    op.to_key = Some(to_key.to_string());
    op
}

fn find<'a>(sections: &'a [Section], id: &str) -> Option<&'a Section> {
    sections.iter().find_map(|section| {
        if section.id.as_deref() == Some(id) {
            Some(section)
        } else {
            find(&section.sections, id)
        }
    })
}

fn row(evaluation: &FoldEvaluation, id: &str) -> (OperationOutcome, Option<&'static str>) {
    let row = evaluation
        .plan
        .operations
        .iter()
        .find(|row| row.id == id)
        .unwrap();
    (row.outcome, row.code)
}

fn title(operations: &[Operation]) -> FoldInput<'_> {
    FoldInput {
        id: "rename-it",
        operations,
        payload: &[],
        policy: IdentityPolicy::Title,
        finish: None,
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-RENAME")]
fn a_rename_follows_the_title_policy() {
    let read = read(&[("openspec/specs/session/spec.md", SESSION)]);
    let ops = [rename("Session timeout")];
    let input = title(&ops);
    let e = plan_input(input, &read.documents, true);
    assert_eq!(row(&e, "op-rename-1"), (OperationOutcome::Apply, None));
    assert_eq!(
        e.plan.operations[0].renamed_to,
        Some(format!("{DOC}#Session_timeout"))
    );
    let sections = &e.documents["openspec/session"].sections;
    let live = find(sections, "Session_timeout").unwrap();
    assert_eq!(live.title, "Session timeout");
    assert_eq!(live.key.as_deref(), Some("Session timeout"));
    assert_eq!(
        live.sections
            .iter()
            .map(|s| s.id.as_deref())
            .collect::<Vec<_>>(),
        [
            Some("Session_timeout-s-Active_session_is_kept"),
            Some("Session_timeout-s-Session_ends_when_idle")
        ]
    );
    assert!(find(sections, "Idle_timeout").unwrap().status.is_some());
    assert_eq!(
        e.touched.iter().map(|u| u.id.as_str()).collect::<Vec<_>>(),
        ["Session_timeout", "Idle_timeout"]
    );
    let native = plan_input(
        FoldInput {
            policy: IdentityPolicy::Identity,
            ..input
        },
        &read.documents,
        true,
    );
    assert_eq!(
        row(&native, "op-rename-1"),
        (OperationOutcome::Refused, Some("invalid-key"))
    );
    let finish = |_: &str, doc: &mut SpecDoc| {
        for section in &mut doc.sections {
            for child in &mut section.sections {
                if child.id.as_deref() == Some("Idle_timeout")
                    && let Some(status) = &mut child.status
                {
                    status.r#ref = Some("#Session_timeout".to_string());
                }
            }
        }
    };
    let hooked = plan_input(
        FoldInput {
            finish: Some(&finish),
            ..input
        },
        &read.documents,
        true,
    );
    let old = find(
        &hooked.documents["openspec/session"].sections,
        "Idle_timeout",
    )
    .unwrap();
    assert_eq!(
        old.status.as_ref().unwrap().r#ref.as_deref(),
        Some("#Session_timeout")
    );
    let digest = vibe_specdoc::unit_digest(old);
    assert_eq!(hooked.plan.operations[0].planned.as_ref(), Some(&digest));
    assert_ne!(
        hooked.plan.operations[0].planned,
        e.plan.operations[0].planned
    );
    assert_eq!(
        hooked
            .touched
            .iter()
            .find(|u| u.id == "Idle_timeout")
            .unwrap()
            .digest,
        digest
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-TARGET-STATE")]
fn title_ids_decide_taken_names_and_conflicts() {
    let read = read(&[("openspec/specs/session/spec.md", SESSION)]);
    for (name, code) in [
        (" Session timeout", "invalid-key"),
        ("Requirements", "target-exists"),
    ] {
        let e = plan_input(title(&[rename(name)]), &read.documents, true);
        assert_eq!(
            row(&e, "op-rename-1"),
            (OperationOutcome::Refused, Some(code))
        );
    }
    let mut add = operation("op-add-1", OperationClass::Add, "Session_timeout");
    add.parent = Some(format!("{DOC}#Requirements"));
    let e = plan_input(
        title(&[rename("Session timeout"), add]),
        &read.documents,
        true,
    );
    for id in ["op-rename-1", "op-add-1"] {
        assert_eq!(
            row(&e, id),
            (OperationOutcome::Refused, Some("conflicting-operations"))
        );
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-PLANNED-DOCUMENTS")]
fn a_dialect_change_is_planned_as_read() {
    let renamed = SESSION.replace(
        "### Requirement: Idle timeout",
        "### Requirement: Session timeout",
    );
    for (session, expected) in [
        (SESSION, OperationOutcome::Apply),
        (renamed.as_str(), OperationOutcome::AlreadyApplied),
    ] {
        let read = read(&[
            ("openspec/specs/session/spec.md", session),
            (
                "openspec/changes/rename-idle-timeout/specs/session/spec.md",
                RENAME,
            ),
        ]);
        let change = read
            .changes
            .iter()
            .find(|c| c.id == "rename-idle-timeout")
            .unwrap();
        let e = plan_input(FoldInput::dialect(change), &read.documents, true);
        assert_eq!(row(&e, "op-rename-617b4267f15a"), (expected, None));
        assert_eq!(
            e.plan.operations[0].renamed_to,
            Some(format!("{DOC}#Session_timeout"))
        );
        assert_eq!(e.plan.change, "rename-idle-timeout");
    }
}
