//! `vibe install` and `vibe reinstall` write the host mirror (PROP-081
//! #HOST-MIRROR-WRITE, #HOST-MIRROR-IS-TRACKED), and `vibe dialect check`
//! reads a real edition (PROP-081 #DIALECT-CHECK-REPORT).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#HOST-MIRROR-WRITE");

mod common;

use std::fs;
use std::path::Path;
use std::process::Output;

use common::UserScratch;
use vibe_dialect::{Diagnostic, Severity, SourceFile, SourceTree, recipe, render_tree};

const SESSION: &str = "# Session\n\n## Purpose\n\nSessions keep a signed-in user recognised between requests for a limited time.\n\n## Requirements\n\n### Requirement: Idle timeout\n\nThe system SHALL end a session after 15 minutes without activity.\n\n#### Scenario: Active session is kept\n\n- **WHEN** a request arrives within 15 minutes\n- **THEN** the session stays open\n";

const TOKENS: &str = "# Tokens\n\n## Purpose\n\nTokens expire.\n\n## Requirements\n\n### Requirement: Expiry\n\nThe system SHALL expire a token after one hour.\n";

const MIRROR: &str = "vibevm/vibespecs/openspec";

fn write(root: &Path, rel: &str, body: &[u8]) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

fn project(edition: &str) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    write(
        root.path(),
        "vibe.toml",
        format!(
            "[project]\ngroup = 'org.acme'\nname = 'auth'\nversion = '1.0.0'\n\n[[project.sources]]\ndirectory = 'openspec'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '{edition}'\nmount = 'openspec'\n"
        )
        .as_bytes(),
    );
    write(
        root.path(),
        "openspec/specs/session/spec.md",
        SESSION.as_bytes(),
    );
    write(
        root.path(),
        "openspec/specs/tokens/spec.md",
        TOKENS.as_bytes(),
    );
    root
}

fn input() -> SourceTree {
    SourceTree {
        files: vec![
            SourceFile {
                path: "specs/session/spec.md".into(),
                bytes: SESSION.as_bytes().to_vec(),
            },
            SourceFile {
                path: "specs/tokens/spec.md".into(),
                bytes: TOKENS.as_bytes().to_vec(),
            },
        ],
    }
}

/// What `render_tree` gives for the fixture, by path inside the mount directory.
fn rendered() -> Vec<(String, Vec<u8>)> {
    let recipe = recipe("openspec", "2.2").unwrap();
    let input = input();
    render_tree(recipe.id(), "openspec", &input, &recipe.lower(&input))
        .into_iter()
        .map(|file| (file.path, file.bytes))
        .collect()
}

/// Every regular file below `directory`, by `/`-separated relative path, sorted.
fn files_below(directory: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(base: &Path, at: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for entry in fs::read_dir(at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(base, &path, out);
            } else {
                let relative: Vec<String> = path
                    .strip_prefix(base)
                    .unwrap()
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy().into_owned())
                    .collect();
                out.push((relative.join("/"), fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(directory, directory, &mut out);
    out.sort();
    out
}

fn install(user: &UserScratch, root: &Path) -> Output {
    let registry = tempfile::tempdir().unwrap();
    user.vibe()
        .args(["install", "--path"])
        .arg(root)
        .arg("--registry")
        .arg(registry.path())
        .arg("--assume-yes")
        .output()
        .unwrap()
}

#[test]
fn install_writes_the_mirror_and_names_a_row_with_error_diagnostics() {
    let user = UserScratch::new();
    let root = project("2.2");
    let output = install(&user, root.path());
    assert!(output.status.success(), "{output:?}");
    assert_eq!(files_below(&root.path().join(MIRROR)), rendered());
    let errors = recipe("openspec", "2.2")
        .unwrap()
        .lower(&input())
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .count();
    assert!(errors > 0, "the requirement Expiry has no scenario");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(&format!(
            "dialect source `openspec`: {errors} error diagnostics; run `vibe dialect check`"
        )),
        "{stderr}"
    );
    if let Ok(ignore) = fs::read_to_string(root.path().join(".gitignore")) {
        assert!(
            !ignore.lines().any(|line| line.contains("vibespecs")),
            "{ignore}"
        );
    }
}

#[test]
fn reinstall_restores_a_mirror_edited_by_hand() {
    let user = UserScratch::new();
    let root = project("2.2");
    assert!(install(&user, root.path()).status.success());
    write(
        root.path(),
        &format!("{MIRROR}/session.xml"),
        b"edited by hand",
    );
    write(root.path(), &format!("{MIRROR}/stray.xml"), b"<spec/>");
    let output = user
        .vibe()
        .arg("reinstall")
        .arg(root.path())
        .arg("--assume-yes")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(files_below(&root.path().join(MIRROR)), rendered());
}

#[test]
fn install_refuses_before_writing_a_mirror_or_a_boot_artifact() {
    let user = UserScratch::new();
    let unread = project("9.9");
    let output = install(&user, unread.path());
    assert!(!output.status.success(), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("the source row for `openspec` names the dialect edition `openspec/9.9`, which this vibe does not read"),
        "{stderr}"
    );
    assert!(!unread.path().join(MIRROR).exists());
    assert!(
        !unread
            .path()
            .join("vibevm/vibespecs/boot/INDEX.md")
            .exists()
    );

    let authored = project("2.2");
    write(authored.path(), &format!("{MIRROR}/notes.md"), b"# Notes\n");
    let output = install(&user, authored.path());
    assert!(!output.status.success(), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr
            .contains("the directory `vibevm/vibespecs/openspec` exists but holds no LOWERED.toml"),
        "{stderr}"
    );
    assert_eq!(
        files_below(&authored.path().join(MIRROR)),
        [("notes.md".to_string(), b"# Notes\n".to_vec())]
    );
}

#[test]
fn a_project_without_a_dialect_row_is_never_lowered() {
    let user = UserScratch::new();
    let root = project("2.2");
    write(
        root.path(),
        "vibe.toml",
        b"[project]\ngroup = 'org.acme'\nname = 'auth'\nversion = '1.0.0'\n",
    );
    let output = install(&user, root.path());
    assert!(output.status.success(), "{output:?}");
    assert!(!root.path().join(MIRROR).exists());
    assert!(!String::from_utf8_lossy(&output.stderr).contains("dialect source"));
}

#[test]
fn no_ignore_rule_of_vibe_init_names_the_mirror() {
    let template = include_str!("../templates/root-gitignore");
    assert!(
        !template.lines().any(|line| line.contains("vibespecs")),
        "{template}"
    );
}

#[test]
fn dialect_check_reports_the_real_lowering() {
    let user = UserScratch::new();
    let root = project("2.2");
    let output = user
        .vibe()
        .args(["dialect", "check", "--json", "--path"])
        .arg(root.path())
        .output()
        .unwrap();
    let recipe = recipe("openspec", "2.2").unwrap();
    let lowered = recipe.lower(&input());
    let mut diagnostics: Vec<Diagnostic> = lowered.diagnostics.clone();
    vibe_dialect::sort_diagnostics(&mut diagnostics);
    for diagnostic in &mut diagnostics {
        diagnostic.file = diagnostic
            .file
            .as_ref()
            .map(|file| format!("openspec/{file}"));
    }
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        report,
        serde_json::json!({
            "protocol": "vibe-dialect-check/1",
            "sources": [{
                "directory": "openspec", "dialect": "openspec", "edition": "2.2",
                "mount": "openspec", "recipe": recipe.id().to_string(), "files": 2,
                "documents": lowered.documents.len(), "changes": lowered.changes.len()
            }],
            "diagnostics": serde_json::to_value(&diagnostics).unwrap()
        })
    );
    assert!(
        !root.path().join(MIRROR).exists(),
        "vibe dialect check writes nothing"
    );
}
