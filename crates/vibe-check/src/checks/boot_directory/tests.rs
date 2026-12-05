use crate::Check;
use std::fs;

use tempfile::tempdir;
use vibe_core::layout;

use crate::test_support::{opts, write_minimal_project};
use crate::{CheckId, Severity, check_project};

#[test]
fn source_policy_skips_empty_authored_bytes_but_keeps_generated_structure() {
    for key in ["sources", "source_exports"] {
        let tmp = tempdir().unwrap();
        let boot = tmp.path().join(layout::current_boot_dir());
        fs::create_dir_all(&boot).unwrap();
        fs::write(tmp.path().join("vibe.toml"), format!("[package]\nname='guard'\ngroup='org.example'\nkind='flow'\nversion='1.0.0'\n{key}=[]\n")).unwrap();
        for name in ["raw.xml", "raw.md", "STATIC.xml", "STATIC.md", "INDEX.md"] {
            fs::write(boot.join(name), "<foreign/>").unwrap();
        }
        let mut report = crate::CheckReport::default();
        super::BootDirectoryCheck.run(tmp.path(), &opts(), &mut report);
        assert_eq!(report.findings.len(), 1, "{:?}", report.findings);
        assert!(
            report.findings[0]
                .message
                .contains("both STATIC.md and STATIC.xml")
        );
    }
}

#[test]
fn source_policy_refuses_invalid_but_skips_unselected_xml() {
    for (suffix, invalid) in [
        ("sources='invalid'\n", true),
        (
            "[[package.sources]]\nfile='raw.xml'\nmedia='application/xml'\ninterpretation='xml-data'\nrole='resource'\nloading='explicit'\n",
            false,
        ),
    ] {
        let tmp = tempdir().unwrap();
        let boot = tmp.path().join(layout::current_boot_dir());
        fs::create_dir_all(&boot).unwrap();
        fs::write(tmp.path().join("vibe.toml"), format!("[package]\nname='guard'\ngroup='org.example'\nkind='flow'\nversion='1.0.0'\n{suffix}")).unwrap();
        fs::write(boot.join("raw.xml"), "<foreign/>").unwrap();
        let mut report = crate::CheckReport::default();
        super::BootDirectoryCheck.run(tmp.path(), &opts(), &mut report);
        assert_eq!(
            report.findings.len(),
            usize::from(invalid),
            "{:?}",
            report.findings
        );
        if invalid {
            assert!(
                report.findings[0]
                    .message
                    .contains("SOURCE-ADMISSION-BOUNDARY")
            );
        }
        assert_eq!(
            fs::read_to_string(boot.join("raw.xml")).unwrap(),
            "<foreign/>"
        );
    }
}

#[test]
fn captured_resource_uses_declared_media_not_its_suffix() {
    let project = tempdir().unwrap();
    let root = project.path();
    write_minimal_project(root);
    let rel = layout::current_boot_dir().join("rules.note");
    let portable = vibe_core::machine_json_path(&rel);
    fs::write(root.join(&rel), "<broken").unwrap();
    for (media, valid) in [("text/markdown", true), ("application/xml", false)] {
        fs::write(root.join("vibe.toml"), format!("[project]\nname='node'\nversion='1.0.0'\n[[project.sources]]\nfile='{portable}'\nmedia='{media}'\ninterpretation='vibe-spec'\nrole='spec'\nloading='scan'\n")).unwrap();
        let mut report = crate::CheckReport::default();
        super::BootDirectoryCheck.run(root, &opts(), &mut report);
        assert_eq!(
            report.findings.len(),
            usize::from(!valid),
            "{:?}",
            report.findings
        );
        if !valid {
            assert_eq!(report.findings[0].path.as_ref(), Some(&rel));
            assert_eq!(report.findings[0].severity, Severity::Error);
        }
    }
}

#[test]
fn boot_dir_accepts_the_loading_model_layout() {
    // PROP-009 §2.5 retired the `NN-` prefix: the generated INDEX.md
    // / STATIC.md and any author-named boot file are all valid.
    let project = tempdir().unwrap();
    write_minimal_project(project.path());
    fs::write(
        project.path().join(layout::current_boot_index()),
        "schema = 1\n",
    )
    .unwrap();
    fs::write(
        project.path().join(layout::current_boot_static_md()),
        "# inline\n",
    )
    .unwrap();
    fs::write(
        project
            .path()
            .join(layout::current_boot_dir())
            .join("rules.md"),
        "# rules\n",
    )
    .unwrap();
    let report = check_project(project.path(), &opts());
    assert!(
        !report
            .findings
            .iter()
            .any(|f| f.check == CheckId::BootDirectory && f.severity == Severity::Error),
        "the loading-model boot layout must not be flagged; got: {:?}",
        report.findings
    );
}

#[test]
fn boot_dir_accepts_either_generated_static_name_but_rejects_both() {
    for name in ["STATIC.md", "STATIC.xml"] {
        let project = tempdir().unwrap();
        write_minimal_project(project.path());
        fs::write(
            project.path().join(layout::current_boot_dir()).join(name),
            "generated stream\n",
        )
        .unwrap();
        let report = check_project(project.path(), &opts());
        assert!(
            !report
                .findings
                .iter()
                .any(|f| { f.check == CheckId::BootDirectory && f.severity == Severity::Error }),
            "{name} alone must pass; got: {:?}",
            report.findings
        );
    }

    let project = tempdir().unwrap();
    write_minimal_project(project.path());
    fs::write(
        project.path().join(layout::current_boot_static_md()),
        "generated\n",
    )
    .unwrap();
    fs::write(
        project.path().join(layout::current_boot_static_xml()),
        "generated\n",
    )
    .unwrap();
    let report = check_project(project.path(), &opts());
    assert!(report.findings.iter().any(|f| {
        f.check == CheckId::BootDirectory
            && f.severity == Severity::Error
            && f.message
                == "both STATIC.md and STATIC.xml exist — the generator owns one; delete the stray"
    }));
}

#[test]
fn boot_dir_non_markdown_file_is_a_warning() {
    let project = tempdir().unwrap();
    write_minimal_project(project.path());
    fs::write(
        project
            .path()
            .join(layout::current_boot_dir())
            .join("notes.txt"),
        "x",
    )
    .unwrap();
    let report = check_project(project.path(), &opts());
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.check == CheckId::BootDirectory && f.severity == Severity::Warning),
        "a non-spec-source file in the boot directory must warn; got: {:?}",
        report.findings
    );
}

mod system_prompt_files;

/// The transaction engine's persistent lock is the ONE engine-owned
/// file the boot directory silently accepts: it is crash-released and
/// survives a successful transaction as normal layout. Exactly that
/// name and nothing else — near misses and the crash-only journal and
/// stage control names stay warnings like any stray.
#[test]
fn boot_dir_accepts_only_the_exact_persistent_lock() {
    let clean = tempdir().unwrap();
    write_minimal_project(clean.path());
    fs::write(
        clean
            .path()
            .join(layout::current_boot_dir())
            .join(layout::BOOT_ARTIFACTS_LOCK),
        "",
    )
    .unwrap();
    let report = check_project(clean.path(), &opts());
    assert!(
        !report
            .findings
            .iter()
            .any(|f| f.check == CheckId::BootDirectory),
        "the exact persistent lock must be engine-owned clean state; got: {:?}",
        report.findings
    );

    // A suffix away from the lock, plus the crash-only controls a
    // crashed transaction leaves behind (journal, stage) — none of
    // them is granted clean-state status.
    let strays = [
        format!("{}.bak", layout::BOOT_ARTIFACTS_LOCK),
        ".vibe-boot-artifacts.transaction.toml".to_string(),
        ".vibe-boot-txn-ABCDEF12-index-after.stage".to_string(),
    ];
    for name in strays {
        let project = tempdir().unwrap();
        write_minimal_project(project.path());
        fs::write(
            project.path().join(layout::current_boot_dir()).join(&name),
            "",
        )
        .unwrap();
        let report = check_project(project.path(), &opts());
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.check == CheckId::BootDirectory
                    && f.severity == Severity::Warning
                    && f.message.contains(name.as_str())),
            "`{name}` must stay a BootDirectory warning; got: {:?}",
            report.findings
        );
    }
}

/// A documentation package owns no boot directory, and the cell
/// must not ask for one: `doc` declares no boot snippet and never
/// enters a boot lane, so the absence is the required state, not a
/// structural defect (PROP-057 ##KIND-DOC-MUST-NOT-EXECUTE). Every
/// other kind still owes the directory.
#[test]
fn a_doc_package_owes_no_boot_directory() {
    let doc = tempdir().unwrap();
    fs::write(
        doc.path().join("vibe.toml"),
        "[package]
name = \"vibevm-docs\"
group = \"org.vibevm.core\"
kind = \"doc\"
         version = \"0.1.0\"
title = \"VibeVM Manual\"
abstract = \"Four answers.\"
         
[[documents]]
package = \"org.vibevm.core/vibevm\"
version = \"^1.0\"
",
    )
    .unwrap();
    let report = check_project(doc.path(), &opts());
    assert!(
        !report
            .findings
            .iter()
            .any(|f| f.check == CheckId::BootDirectory),
        "documentation owes no boot directory; got: {:?}",
        report.findings
    );

    // The control: the same tree as a `flow` still owes it.
    let flow = tempdir().unwrap();
    fs::write(
        flow.path().join("vibe.toml"),
        "[package]
name = \"wal\"
group = \"org.vibevm\"
kind = \"flow\"
         version = \"0.1.0\"
",
    )
    .unwrap();
    let report = check_project(flow.path(), &opts());
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.check == CheckId::BootDirectory && f.severity == Severity::Error),
        "every other kind still owes the directory; got: {:?}",
        report.findings
    );
}

/// PROP-045 ##LOADER-LAW: a dialect-XML boot file is a first-class
/// authored boot file — and one that does not speak the dialect is an
/// error, not a silent skip.
#[test]
fn boot_dir_accepts_dialect_xml_and_rejects_a_foreign_one() {
    let good = tempdir().unwrap();
    write_minimal_project(good.path());
    fs::write(
        good.path()
            .join(layout::current_boot_dir())
            .join("rules.xml"),
        "<spec xmlns=\"https://vibevm.org/spec/1\">\n  \
         <p><fact id=\"BOOT\" status=\"impl/done\">one rule</fact></p>\n</spec>",
    )
    .unwrap();
    let report = check_project(good.path(), &opts());
    assert!(
        !report
            .findings
            .iter()
            .any(|f| f.check == CheckId::BootDirectory),
        "a dialect XML boot file must pass clean; got: {:?}",
        report.findings
    );

    let bad = tempdir().unwrap();
    write_minimal_project(bad.path());
    fs::write(
        bad.path()
            .join(layout::current_boot_dir())
            .join("rules.xml"),
        "<spec><bogus>x</bogus></spec>",
    )
    .unwrap();
    let report = check_project(bad.path(), &opts());
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.check == CheckId::BootDirectory
                && f.severity == Severity::Error
                && f.message.contains("dialect")),
        "a foreign XML boot file must be an error naming the dialect; got: {:?}",
        report.findings
    );
}

/// One document, one form (PROP-045 ##TARGET-MIXED): `X.md` + `X.xml`
/// in the boot directory is a loud error naming both files.
#[test]
fn boot_dir_pair_collision_is_an_error() {
    let project = tempdir().unwrap();
    write_minimal_project(project.path());
    let boot = project.path().join(layout::current_boot_dir());
    fs::write(boot.join("dup.md"), "# dup\n").unwrap();
    fs::write(
        boot.join("dup.xml"),
        "<spec xmlns=\"https://vibevm.org/spec/1\"/>",
    )
    .unwrap();
    let report = check_project(project.path(), &opts());
    let hit = report
        .findings
        .iter()
        .find(|f| f.check == CheckId::BootDirectory && f.severity == Severity::Error)
        .expect("the pair must be an error");
    assert_eq!(
        hit.path.as_deref(),
        Some(layout::current_boot_dir().join("dup.md").as_path())
    );
    assert!(hit.message.contains("dup.md"), "{}", hit.message);
    assert!(hit.message.contains("dup.xml"), "{}", hit.message);
    assert!(hit.message.contains("one document, one form"));
}
