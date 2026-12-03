//! Local revision and parser-buffer regression fixtures.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-EVIDENCE");
use super::{MapState, provenance::Boundary, snapshot};
use specmap_core::{
    config::Config,
    observed::{self, Operation},
};
use std::{fs, path::Path, process::Command};
use vibe_workspace::vibedeps::sha256_bytes;

const SRC: &str = "crates/checks/src/lib.rs";
const GOOD: &str =
    "#[verifies(\"spec://org.example/demo/common/SESSION#Rule\")]\nfn committed() {}\n";
const EDIT: &str =
    "#[verifies(\"spec://org.example/demo/common/SESSION#Other\")]\nfn changed() {}\n";
const CONFIG: &str = "namespace = 'org.example/demo'\nscan_roots = ['crates/checks']\nspec_roots = ['vibevm/vibespecs']\n";
fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim_end().to_owned()
}
fn commit(root: &Path) {
    git(root, &["add", "-f", "."]);
    git(
        root,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "fixture",
        ],
    );
}
fn fixture(root: &Path, config: &str) {
    let docs = root.join("vibevm/vibespecs/common");
    fs::create_dir_all(&docs).unwrap();
    fs::create_dir_all(root.join("crates/checks/src")).unwrap();
    fs::create_dir(root.join(".vibe")).unwrap();
    fs::write(docs.join("SESSION.xml"), r#"<spec xmlns="https://vibevm.org/spec/1"><section id="Rule" title="Rule" kind="req"/></spec>"#).unwrap();
    fs::write(root.join(SRC), GOOD).unwrap();
    fs::write(root.join("crates/checks/src/z.rs"), "").unwrap();
    fs::write(root.join("specmap.toml"), config).unwrap();
    fs::write(root.join(".gitignore"), "ignored.rs\n").unwrap();
    fs::write(root.join("vibe.toml"), "").unwrap();
    let inputs = [
        ("specmap.toml", Some(sha256_bytes(config.as_bytes()))),
        ("vibe.toml", Some(sha256_bytes(b""))),
        ("vibe.lock", None),
    ]
    .map(|(path, sha256)| serde_json::json!({"root":root,"path":path,"sha256":sha256}));
    let authority = serde_json::json!({"schema":1,"workspace_root":root,"selected_node":".","self_coordinate":"org.example/demo","self_namespace":"org.example/demo","node_roots":{},"dependencies":[],"inputs":inputs});
    fs::write(
        root.join(".vibe/specmap-authority.json"),
        authority.to_string(),
    )
    .unwrap();
}
#[cfg(unix)] // Clean blob witnesses require executable-mode observations.
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-EVIDENCE")]
fn wildcard_walk_root_allows_one_repeat_only() {
    use specmap_core::observed::Kind;

    let Some(ref project) = isolated_project("wildcard_walk_root_allows_one_repeat_only") else {
        return;
    };
    let root = project.as_path();
    fixture(root, &CONFIG.replace("'crates/checks'", "'crates/*'"));
    git(root, &["init", "-q"]);
    commit(root);
    let before = Boundary::capture(root);
    let (_, mut witness) = crate::docscan::observed_host_map(root).unwrap();
    assert_eq!(before.finish(root, &witness).1, MapState::Clean);

    let check = |w: &observed::ReadWitness, expected| {
        assert_eq!(Boundary::capture(root).finish(root, w).1, expected)
    };
    for (path, kind) in [(SRC, Kind::File), ("crates/checks", Kind::Directory)] {
        witness.membership.push((path.into(), kind));
        check(&witness, MapState::Unknown);
        witness.membership.pop();
    }
    let sibling = root.join("crates/new");
    fs::create_dir(&sibling).unwrap(); // Empty sibling is invisible to Git status.
    check(&witness, MapState::Dirty);
    fs::remove_dir(sibling).unwrap();
    fs::write(root.join(SRC), EDIT).unwrap();
    check(&witness, MapState::Dirty);
    fs::write(root.join(SRC), GOOD).unwrap();

    // Without an enumeration of its own, the duplicated child is not a walk root.
    witness
        .directories
        .retain(|p| p != Path::new("crates/checks"));
    check(&witness, MapState::Unknown);
}

fn transient(p: &Path, op: Operation) -> std::io::Result<()> {
    if op == Operation::Read && p.ends_with(SRC) {
        fs::write(p, EDIT)?;
    }
    if op == Operation::Read && p.ends_with("src/z.rs") {
        fs::write(p.with_file_name("lib.rs"), GOOD)?;
    }
    Ok(())
}

fn isolated_project(test_name: &str) -> Option<std::path::PathBuf> {
    const KEY: &str = "VIBE_COVERAGE_PROVENANCE_FIXTURE";
    let Some(root) = std::env::var_os(KEY) else {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap().join("project");
        // Isolate policy discovery without modifying the parallel test runner's environment.
        let status = Command::new(std::env::current_exe().unwrap())
            .args([test_name, "--nocapture"])
            .env(KEY, &root)
            .env("VIBE_SETTINGS", root.join("settings"))
            .status()
            .unwrap();
        assert!(status.success());
        return None;
    };
    let root = std::path::PathBuf::from(root);
    fs::create_dir(&root).unwrap(); // Never populate an existing path supplied by the environment.
    Some(root)
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-EVIDENCE")]
fn coverage_provenance_rejects_dirty_untracked_and_midbuild_change() {
    let Some(ref project) =
        isolated_project("coverage_provenance_rejects_dirty_untracked_and_midbuild_change")
    else {
        return;
    };
    let root = project.as_path();
    fixture(root, CONFIG);
    let outside = snapshot(root).unwrap();
    assert_eq!((outside.head, outside.state), (None, MapState::Unknown));
    git(root, &["init", "-q"]);
    commit(root);
    let head = git(root, &["rev-parse", "HEAD"]);
    let index = || fs::read(root.join(".git/index")).unwrap();
    let check = |state| {
        let old = index();
        let map = snapshot(root).unwrap();
        assert_eq!(map.state, state);
        assert_eq!(map.head.as_ref(), Some(&head));
        assert_eq!(old, index());
    };
    if !cfg!(unix) {
        check(MapState::Unknown); // No executable mode in the parser's blob witness.
        return;
    }
    check(MapState::Clean);
    fs::write(root.join(SRC), EDIT).unwrap();
    check(MapState::Dirty);
    git(root, &["add", SRC]);
    check(MapState::Dirty);
    git(
        root,
        &["restore", "--source=HEAD", "--staged", "--worktree", SRC],
    );
    for name in ["new.rs", "ignored.rs"] {
        let path = root.join("crates/checks/src").join(name);
        fs::write(&path, GOOD).unwrap();
        check(MapState::Dirty);
        fs::remove_file(path).unwrap();
    }
    git(root, &["update-index", "--assume-unchanged", SRC]);
    check(MapState::Unknown);
    git(root, &["update-index", "--no-assume-unchanged", SRC]);
    let old = index();
    let before = Boundary::capture(root);
    let (map, witness) = observed::observe(root, || {
        observed::set_io_hook(transient);
        Ok(crate::docscan::host_map(
            root,
            &Config::load(root)?.unwrap(),
        ))
    })
    .unwrap();
    assert!(
        map.edges
            .iter()
            .any(|e| e.fromSymbol == "checks::changed" && e.uri.ends_with("#Other"))
    );
    assert_eq!(fs::read_to_string(root.join(SRC)).unwrap(), GOOD);
    assert!(!witness.incomplete);
    let (oid, state) = before.finish(root, &witness);
    assert_eq!((oid, state), (Some(head.clone()), MapState::Dirty));
    assert_eq!(index(), old);
    check(MapState::Clean);
    let before = Boundary::capture(root);
    let (_, mut witness) = crate::docscan::observed_host_map(root).unwrap();
    witness.incomplete = true;
    assert_eq!(
        before.finish(root, &witness),
        (Some(head.clone()), MapState::Unknown)
    );
    let before = Boundary::capture(root);
    let (_, w) = observed::observe(root, || {
        observed::set_io_hook(|p, op| {
            if op == Operation::Read && p.ends_with("src/z.rs") {
                fs::write(p.with_file_name("lib.rs"), EDIT)?;
                commit(p.ancestors().nth(4).unwrap());
            }
            Ok(())
        });
        Ok(crate::docscan::host_map(
            root,
            &Config::load(root)?.unwrap(),
        ))
    })
    .unwrap();
    assert_eq!(before.finish(root, &w), (None, MapState::Unknown));
    fs::write(root.join(SRC), [0xff]).unwrap();
    commit(root);
    assert!(snapshot(root).unwrap_err().to_string().contains("lib.rs"));
}
