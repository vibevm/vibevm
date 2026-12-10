//! The host mirror (PROP-081 #HOST-MIRROR-WRITE).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#HOST-MIRROR-WRITE");

use std::fs;
use std::path::Path;

use vibe_dialect::{SourceFile, SourceTree, recipe, render_tree};

use super::write_host_mirrors;
use crate::{Workspace, WorkspaceError};

const SPEC: &str = "# Session\n\n## Purpose\n\nSessions keep a signed-in user recognised between requests for a limited time.\n\n## Requirements\n\n### Requirement: Idle timeout\n\nThe system SHALL end a session after 15 minutes without activity.\n\n#### Scenario: Active session is kept\n\n- **WHEN** a request arrives within 15 minutes\n- **THEN** the session stays open\n";

const ROW: &str = "\n[[project.sources]]\ndirectory = 'openspec'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '2.2'\nmount = 'openspec'\n";

const UNREAD: &str = "\n[[project.sources]]\ndirectory = 'other'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '9.9'\nmount = 'other'\n";

const MIRROR: &str = "vibevm/vibespecs/openspec";

#[test]
fn overlay_worktree_mirrors_are_isolated() {
    let root = project(&format!("{ROW}anchor = 'target'\n"));
    let a = project(ROW);
    let b = project(ROW);
    write(
        b.path(),
        "openspec/specs/session/spec.md",
        SPEC.replace("15 minutes", "30 minutes").as_bytes(),
    );
    let ws = Workspace::discover(root.path()).unwrap();
    // Generic host installs have no authority over either checkout.
    write_host_mirrors(&ws).unwrap();
    assert!(!root.path().join(MIRROR).exists());
    let sync = |target: &Path| {
        super::sync_node_dialect_mirrors_anchored(root.path(), &ws.root_manifest, Some(target))
            .unwrap()
    };
    assert!(sync(a.path())[0].written > 0);
    assert!(sync(b.path())[0].written > 0);
    let key_a = crate::user_project::stealth::checkout_key(a.path()).unwrap();
    let key_b = crate::user_project::stealth::checkout_key(b.path()).unwrap();
    let base = root.path().join(".vibe/mirrors");
    let before = files_below(&base.join(&key_b));
    write(
        root.path(),
        &format!(".vibe/mirrors/{key_a}/openspec/stale.xml"),
        b"stale",
    );
    assert!(sync(a.path())[0].removed > 0);
    assert_eq!(before, files_below(&base.join(&key_b)));
    assert!(base.join(&key_a).join(".mirror.lock").is_file());
    assert_ne!(files_below(&base.join(&key_a)), before);
}

#[test]
fn target_anchor_requires_bound_checkout() {
    let root = project(&format!("{ROW}anchor = 'target'\n"));
    let ws = Workspace::discover(root.path()).unwrap();
    let error = super::sync_node_dialect_mirrors_anchored(root.path(), &ws.root_manifest, None)
        .unwrap_err();
    assert!(error.to_string().contains("--source-dir"));
    assert!(
        super::sync_node_dialect_mirrors_anchored(
            root.path(),
            &ws.root_manifest,
            Some(root.path())
        )
        .is_err()
    );
    assert!(!root.path().join(".vibe/mirrors").exists());
}

#[cfg(unix)]
#[test]
fn target_mirror_lock_refuses_symlink_ancestry() {
    let root = project(&format!("{ROW}anchor = 'target'\n"));
    let target = project(ROW);
    let escaped = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(escaped.path(), root.path().join(".vibe")).unwrap();
    let ws = Workspace::discover(root.path()).unwrap();
    assert!(
        super::sync_node_dialect_mirrors_anchored(
            root.path(),
            &ws.root_manifest,
            Some(target.path())
        )
        .is_err()
    );
    assert!(fs::read_dir(escaped.path()).unwrap().next().is_none());
}

#[test]
fn concurrent_target_mirror_writers_share_the_lock() {
    let root = project(&format!("{ROW}anchor = 'target'\n"));
    let target = project(ROW);
    let manifest = Workspace::discover(root.path()).unwrap().root_manifest;
    std::thread::scope(|scope| {
        let first = scope.spawn(|| {
            super::sync_node_dialect_mirrors_anchored(root.path(), &manifest, Some(target.path()))
        });
        let second = scope.spawn(|| {
            super::sync_node_dialect_mirrors_anchored(root.path(), &manifest, Some(target.path()))
        });
        let a = first.join().unwrap().unwrap();
        let b = second.join().unwrap().unwrap();
        assert_eq!(
            usize::from(a[0].written > 0) + usize::from(b[0].written > 0),
            1
        );
    });
}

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

fn mirror(root: &Path) -> Result<(), WorkspaceError> {
    write_host_mirrors(&Workspace::discover(root).unwrap())
}

/// What `render_tree` gives for the fixture, by path inside the mount directory.
fn rendered() -> Vec<(String, Vec<u8>)> {
    let input = SourceTree {
        files: vec![SourceFile {
            path: "specs/session/spec.md".into(),
            bytes: SPEC.as_bytes().to_vec(),
        }],
    };
    let recipe = recipe("openspec", "2.2").unwrap();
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

#[test]
fn the_mirror_holds_exactly_the_rendered_tree() {
    let root = project(ROW);
    mirror(root.path()).unwrap();
    let mount = root.path().join(MIRROR);
    assert_eq!(files_below(&mount), rendered());
    let document = rendered()
        .into_iter()
        .find(|(path, _)| path.ends_with(".xml"))
        .unwrap()
        .0;
    write(
        root.path(),
        &format!("{MIRROR}/{document}"),
        b"edited by hand",
    );
    write(root.path(), &format!("{MIRROR}/stray.xml"), b"<spec/>");
    write(
        root.path(),
        &format!("{MIRROR}/old/deeper/stray.xml"),
        b"<spec/>",
    );
    fs::create_dir_all(mount.join("old/empty")).unwrap();
    mirror(root.path()).unwrap();
    assert_eq!(files_below(&mount), rendered());
    assert!(!mount.join("old").exists());
}

#[test]
fn a_mirror_whose_row_was_removed_is_left_as_it_is() {
    let root = project(ROW);
    mirror(root.path()).unwrap();
    write(
        root.path(),
        "vibe.toml",
        b"[project]\ngroup = 'org.acme'\nname = 'auth'\nversion = '1.0.0'\n",
    );
    write(root.path(), &format!("{MIRROR}/stray.xml"), b"<spec/>");
    mirror(root.path()).unwrap();
    assert!(root.path().join(MIRROR).join("stray.xml").exists());
}

#[test]
fn an_edition_no_recipe_reads_refuses_before_anything_is_written() {
    let root = project(&format!("{ROW}{UNREAD}"));
    let error = mirror(root.path()).unwrap_err().to_string();
    assert!(
        error.contains("unsupported-edition: the source row for `other` names the dialect edition `openspec/9.9`, which this vibe does not read"),
        "{error}"
    );
    assert!(!root.path().join(MIRROR).exists());
}

#[test]
fn an_authored_mount_directory_refuses_and_is_left_alone() {
    let root = project(ROW);
    write(root.path(), &format!("{MIRROR}/notes.md"), b"# Notes\n");
    let error = mirror(root.path()).unwrap_err().to_string();
    assert!(
        error.contains("the directory `vibevm/vibespecs/openspec` exists but holds no LOWERED.toml; vibe writes a lowered tree only into a directory it generated"),
        "{error}"
    );
    assert_eq!(
        files_below(&root.path().join(MIRROR)),
        [("notes.md".to_string(), b"# Notes\n".to_vec())]
    );
}
