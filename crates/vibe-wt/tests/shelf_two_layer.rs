#![deny(unsafe_code)]
use std::{fs, path::Path, process::Command};
use vibe_wt::{WtError, git_client::*, shelf::*};

fn git(p: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(p)
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_WORK_TREE")
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}
fn contents(changes: &[usize]) -> String {
    (1..=50)
        .map(|i| {
            if changes.contains(&i) {
                format!("edit {i}\n")
            } else {
                format!("line {i}\n")
            }
        })
        .collect()
}
fn write(p: &Path, changes: &[usize]) {
    fs::write(p.join("file"), contents(changes)).unwrap();
}
fn init() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    git(p, &["init", "-qb", "main"]);
    for (key, value) in [
        ("user.name", "Tester"),
        ("user.email", "tester@example.invalid"),
        ("core.autocrlf", "false"),
        ("commit.gpgsign", "false"),
    ] {
        git(p, &["config", key, value]);
    }
    write(p, &[]);
    fs::write(p.join("other"), "base\n").unwrap();
    fs::write(p.join("doc.txt"), "base\n").unwrap();
    git(p, &["add", "."]);
    git(p, &["commit", "-qm", "base"]);
    d
}
fn prepare(p: &Path) {
    write(p, &[2, 22]);
    fs::write(p.join("other"), "staged\n").unwrap();
    git(p, &["add", "file", "other"]);
    write(p, &[2, 12, 22, 32]);
}
fn save(p: &Path) -> String {
    let mut s = SelectionSet::default();
    for hunk_index in [0, 1] {
        s.select_hunk(
            "file",
            HunkSelection {
                hunk_index,
                lines: None,
            },
        );
    }
    shelve_selected(p, &s, &["file".into()], &Default::default())
        .unwrap()
        .shelf_id
        .unwrap()
}
fn assert_state(p: &Path, i: &[usize], w: &[usize]) {
    assert_eq!(git(p, &["show", ":file"]), contents(i));
    assert_eq!(fs::read_to_string(p.join("file")).unwrap(), contents(w));
    assert_eq!(git(p, &["show", ":other"]), "staged\n");
}
fn manifest(p: &Path, id: &str) -> Vec<u8> {
    fs::read(
        ShelfStore::new(&p.join(".git"))
            .shelves_dir()
            .join(id)
            .join("manifest.json"),
    )
    .unwrap()
}
#[test]
fn shelf_partial_mm_roundtrip() {
    let d = init();
    let p = d.path();
    prepare(p);
    let index = git(p, &["ls-files", "--stage"]);
    let id = save(p);
    assert_state(p, &[22], &[22, 32]);
    let m: ShelfManifest = serde_json::from_slice(&manifest(p, &id)).unwrap();
    assert_eq!(m.staged_entries.len(), 1);
    assert_eq!(m.working_entries.len(), 1);
    assert!(
        unshelve_selected(p, &id, &Default::default())
            .unwrap()
            .is_applied()
    );
    assert_state(p, &[2, 22], &[2, 12, 22, 32]);
    assert_eq!(index, git(p, &["ls-files", "--stage"]));
}
#[test]
fn shelf_disjoint_staged_and_retry() {
    let d = init();
    let p = d.path();
    prepare(p);
    let id = save(p);
    write(p, &[22, 42]);
    git(p, &["add", "file"]);
    write(p, &[22, 32, 42]);
    for keep_shelf in [true, false] {
        assert!(
            unshelve_selected(
                p,
                &id,
                &UnshelveSelectedOptions {
                    keep_shelf,
                    ..Default::default()
                }
            )
            .unwrap()
            .is_applied()
        );
        assert_state(p, &[2, 22, 42], &[2, 12, 22, 32, 42]);
    }
}
#[test]
fn shelf_divergent_index_or_work_refuses_and_preserves_shelf() {
    for staged in [false, true] {
        let d = init();
        let p = d.path();
        prepare(p);
        let id = save(p);
        let before = manifest(p, &id);
        let conflict = contents(&[22, 32]).replace("line 2\n", "divergent\n");
        fs::write(p.join("file"), &conflict).unwrap();
        if staged {
            git(p, &["add", "file"]);
            write(p, &[22, 32]);
        }
        let idx = fs::read(p.join(".git/index")).unwrap();
        let w = fs::read(p.join("file")).unwrap();
        let out = unshelve_selected(p, &id, &Default::default()).unwrap();
        assert!(!out.conflicts().is_empty());
        assert_eq!(manifest(p, &id), before);
        assert_eq!(fs::read(p.join(".git/index")).unwrap(), idx);
        assert_eq!(fs::read(p.join("file")).unwrap(), w);
        write(p, &[22]);
        git(p, &["add", "file"]);
        write(p, &[22, 32]);
        assert!(
            unshelve_selected(p, &id, &Default::default())
                .unwrap()
                .is_applied()
        );
        assert_state(p, &[2, 22], &[2, 12, 22, 32]);
    }
}
#[test]
fn shelf_busy_lock_never_touched() {
    let d = init();
    let p = d.path();
    prepare(p);
    let id = save(p);
    let before = manifest(p, &id);
    let lock = p.join(".git/index.lock");
    fs::write(&lock, b"busy").unwrap();
    assert!(matches!(
        unshelve_selected(p, &id, &Default::default()),
        Err(WtError::GitIndexLocked { .. })
    ));
    let mut s = SelectionSet::default();
    let paths = ["file".into()];
    s.select_all(&paths);
    assert!(matches!(
        shelve_selected(p, &s, &paths, &Default::default()),
        Err(WtError::GitIndexLocked { .. })
    ));
    assert_eq!(fs::read(lock).unwrap(), b"busy");
    assert_eq!(manifest(p, &id), before);
    assert_state(p, &[22], &[22, 32]);
}
