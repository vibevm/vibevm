//! The cell `lowered_mirror` (PROP-081 #MIRROR-CHECK).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#MIRROR-CHECK");

use std::fs;
use std::path::{Path, PathBuf};

use vibe_dialect::{SourceFile, SourceTree, recipe, render_tree};

use super::LoweredMirrorCheck;
use crate::test_support::{opts, write_minimal_project};
use crate::{Check, CheckId, CheckReport, Finding, Severity};

const SPEC: &str = "# Session\n\n## Purpose\n\nSessions keep a signed-in user recognised between requests for a limited time.\n\n## Requirements\n\n### Requirement: Idle timeout\n\nThe system SHALL end a session after 15 minutes without activity.\n\n#### Scenario: Active session is kept\n\n- **WHEN** a request arrives within 15 minutes\n- **THEN** the session stays open\n";

const ROW: &str = "\n[[project.sources]]\ndirectory = 'openspec'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '2.2'\nmount = 'openspec'\n";

const UNREAD: &str = "\n[[project.sources]]\ndirectory = 'other'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '9.9'\nmount = 'other'\n";

const MIRROR: &str = "vibevm/vibespecs/openspec";

fn write(root: &Path, rel: &str, body: &[u8]) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

fn project(rows: &str) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    write(
        root.path(),
        "vibe.toml",
        format!("[project]\ngroup = 'org.acme'\nname = 'auth'\nversion = '1.0.0'\n{rows}")
            .as_bytes(),
    );
    write(
        root.path(),
        "openspec/specs/session/spec.md",
        SPEC.as_bytes(),
    );
    root
}

/// Write the mirror exactly as `render_tree` gives it.
fn write_mirror(root: &Path) {
    let input = SourceTree {
        files: vec![SourceFile {
            path: "specs/session/spec.md".into(),
            bytes: SPEC.as_bytes().to_vec(),
        }],
    };
    let recipe = recipe("openspec", "2.2").unwrap();
    for file in render_tree(recipe.id(), "openspec", &input, &recipe.lower(&input)) {
        write(root, &format!("{MIRROR}/{}", file.path), &file.bytes);
    }
}

fn findings(root: &Path) -> Vec<Finding> {
    let mut report = CheckReport::default();
    LoweredMirrorCheck.run(root, &opts(), &mut report);
    report.findings
}

fn assert_stale(found: &[Finding]) {
    assert_eq!(found.len(), 1, "{found:?}");
    let finding = &found[0];
    assert_eq!(finding.check, CheckId::LoweredMirror);
    assert_eq!(finding.severity, Severity::Warning);
    assert_eq!(finding.path, Some(PathBuf::from(MIRROR)));
    assert_eq!(finding.line, None);
    assert_eq!(
        finding.message,
        "stale lowered mirror `openspec`; run `vibe reinstall`"
    );
    assert_eq!(finding.fix.as_deref(), Some("run vibe reinstall"));
}

#[test]
fn a_current_mirror_and_a_node_without_dialect_rows_give_nothing() {
    let root = project(ROW);
    write_mirror(root.path());
    assert!(findings(root.path()).is_empty());
    let plain = tempfile::tempdir().unwrap();
    write_minimal_project(plain.path());
    assert!(findings(plain.path()).is_empty());
}

#[test]
fn a_missing_extra_or_changed_file_gives_one_warning_per_row() {
    let missing = project(ROW);
    assert_stale(&findings(missing.path()));
    assert!(
        !missing.path().join(MIRROR).exists(),
        "the cell writes nothing"
    );

    let extra = project(ROW);
    write_mirror(extra.path());
    write(extra.path(), &format!("{MIRROR}/stray.xml"), b"<spec/>");
    assert_stale(&findings(extra.path()));

    let changed = project(ROW);
    write_mirror(changed.path());
    fs::write(document_of(changed.path()), b"edited by hand").unwrap();
    assert_stale(&findings(changed.path()));

    let gone = project(ROW);
    write_mirror(gone.path());
    fs::remove_file(document_of(gone.path())).unwrap();
    assert_stale(&findings(gone.path()));
}

/// The first lowered document of the mirror.
fn document_of(root: &Path) -> PathBuf {
    fs::read_dir(root.join(MIRROR))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().is_some_and(|extension| extension == "xml"))
        .unwrap()
}

#[test]
fn an_authored_mount_directory_and_an_unread_edition_are_errors() {
    let authored = project(ROW);
    write(authored.path(), &format!("{MIRROR}/notes.md"), b"# Notes\n");
    let found = findings(authored.path());
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].severity, Severity::Error);
    assert_eq!(found[0].path, Some(PathBuf::from(MIRROR)));
    assert_eq!(
        found[0].message,
        "the directory `vibevm/vibespecs/openspec` exists but holds no LOWERED.toml; move its files out, then run `vibe reinstall`"
    );
    assert_eq!(found[0].fix, None);

    let unread = project(&format!("{ROW}{UNREAD}"));
    write_mirror(unread.path());
    let found = findings(unread.path());
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].severity, Severity::Error);
    assert_eq!(found[0].path, Some(PathBuf::from("other")));
    assert_eq!(
        found[0].message,
        "the source row for `other` names the dialect edition `openspec/9.9`, which this vibe does not read; `vibe dialect list` shows the editions it reads"
    );
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES"
)]
fn lowered_mirror_checks_per_worktree_target_mirror() {
    let host = project(&format!("{ROW}anchor = 'target'\n"));
    let root = host.path();
    let manifest = vibe_core::manifest::Manifest::read(root.join("vibe.toml")).unwrap();
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    for (target, content) in [
        (a.path(), SPEC.to_owned()),
        (b.path(), SPEC.replace("15 minutes", "7 minutes")),
    ] {
        write(target, "openspec/specs/session/spec.md", content.as_bytes());
        vibe_workspace::install::sync_node_dialect_mirrors_anchored(root, &manifest, Some(target))
            .unwrap();
    }
    let check = |target| {
        crate::check_project_with_target(root, target, &opts())
            .findings
            .into_iter()
            .filter(|f| f.check == CheckId::LoweredMirror)
            .collect::<Vec<_>>()
    };
    assert!(check(Some(a.path())).is_empty());
    assert!(check(Some(b.path())).is_empty());
    let missing = check(None);
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].severity, Severity::Error);
    assert!(missing[0].message.contains("--source-dir"));
    write(
        a.path(),
        "openspec/specs/session/spec.md",
        SPEC.replace("15 minutes", "3 minutes").as_bytes(),
    );
    let stale = check(Some(a.path()));
    let key = vibe_workspace::user_project::stealth::checkout_key(a.path()).unwrap();
    assert_eq!(stale.len(), 1);
    assert_eq!(stale[0].severity, Severity::Warning);
    assert_eq!(
        stale[0].path,
        Some(PathBuf::from(format!(".vibe/mirrors/{key}/openspec")))
    );
    assert!(check(Some(b.path())).is_empty());
}
