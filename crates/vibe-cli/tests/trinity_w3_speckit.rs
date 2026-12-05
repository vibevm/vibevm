//! Install the classic provider in one project and follow its discovery card for another.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_test_support::UserScratch;

const SLOT: &str = "vibevm/vibedeps/org.vibevm.speckit.speckit/1.0.0";
const CARD: &str = "skills/speckit-classic-setup/SKILL.md";

#[derive(Debug, PartialEq, Eq)]
enum Node {
    Dir,
    File(Vec<u8>),
    Link(PathBuf),
}

// Record directory entries too: an empty directory or dangling link is user data.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, (u32, Node)> {
    let mut result = BTreeMap::new();
    let mut paths = vec![root.to_owned()];
    while let Some(path) = paths.pop() {
        let meta = fs::symlink_metadata(&path).unwrap();
        #[cfg(unix)]
        let mode = std::os::unix::fs::PermissionsExt::mode(&meta.permissions());
        #[cfg(not(unix))]
        let mode = u32::from(meta.permissions().readonly());
        let node = if meta.is_symlink() {
            Node::Link(fs::read_link(&path).unwrap())
        } else if meta.is_dir() {
            paths.extend(fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
            Node::Dir
        } else {
            assert!(meta.is_file());
            Node::File(fs::read(&path).unwrap())
        };
        result.insert(path.strip_prefix(root).unwrap().to_owned(), (mode, node));
    }
    result
}

fn document(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn make_checkout(root: &Path) {
    for (name, bytes) in [
        ("specs/001-export/spec.md", b"# Export\r\n".as_slice()),
        (
            ".specify/feature.json",
            br#"{"feature_directory":"specs/001-export"}"#,
        ),
        (".specify/init-options.json", br#"{"integration":"codex"}"#),
        (".agents/skills/speckit-plan/SKILL.md", b"# local card"),
        (".specify/templates/spec-template.md", b"local template"),
        (".specify/presets/local/opaque", b"\x00\xff"),
    ] {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    fs::create_dir_all(root.join(".specify/extensions/empty")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("missing", root.join(".unresolved")).unwrap();
}

// The supplied stand-in answers only the card's version query; no upstream runtime is tested here.
fn version_fixture(bin: &Path) -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = bin.join("specify");
        fs::write(
            &path,
            "#!/bin/sh\n[ \"$#:$1\" = 1:version ] || exit 2\nprintf 'CLI Version: 1.4.8\\n'\n",
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    }
    #[cfg(windows)]
    {
        let path = bin.join("specify.cmd");
        fs::write(
            &path,
            "@if not \"%*\"==\"version\" exit /b 2\r\n@echo CLI Version: 1.4.8\r\n",
        )
        .unwrap();
        path
    }
}

#[test]
fn w3_classic_preflight_preserves_upstream() {
    let scratch = UserScratch::new();
    let consumer = tempfile::tempdir().unwrap();
    let checkout = tempfile::tempdir().unwrap();
    let (root, target) = (consumer.path(), checkout.path());
    make_checkout(target);
    let before = snapshot(target);
    fs::write(root.join("vibe.toml"), "[project]\ngroup='org.example'\nname='consumer'\nversion='1.0.0'\n[requires.packages]\n'flow:org.vibevm.speckit/speckit'='=1.0.0'\n").unwrap();
    let registry = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks");
    let install = scratch
        .vibe()
        .current_dir(root)
        .args(["--offline", "install", "--assume-yes", "--registry"])
        .arg(registry)
        .output()
        .unwrap();
    assert!(
        install.status.success(),
        "install classic: {} {}",
        String::from_utf8_lossy(&install.stdout),
        String::from_utf8_lossy(&install.stderr)
    );
    assert_eq!(
        snapshot(target),
        before,
        "installation touched vanilla checkout"
    );
    let lock: toml::Table = toml::from_str(&document(&root.join("vibe.lock"))).unwrap();
    let packages = lock["package"].as_array().unwrap();
    assert_eq!(packages.len(), 1);
    for (field, value) in [
        ("group", "org.vibevm.speckit"),
        ("name", "speckit"),
        ("version", "1.0.0"),
    ] {
        assert_eq!(packages[0][field].as_str(), Some(value));
    }
    let slot = root.join(SLOT);
    let manifest: toml::Table = toml::from_str(&document(&slot.join("vibe.toml"))).unwrap();
    for key in manifest.keys() {
        assert!(
            ["package", "compatibility", "boot_snippet", "skill"].contains(&key.as_str()),
            "unexpected classic capability: {key}"
        );
    }
    let skills = manifest["skill"].as_array().unwrap();
    assert_eq!(skills.len(), 1);
    assert_eq!(skills[0]["name"].as_str(), Some("speckit-classic-setup"));
    let index: toml::Table =
        toml::from_str(&document(&root.join("vibevm/vibespecs/boot/INDEX.md"))).unwrap();
    let snippet = format!(
        "{SLOT}/{}",
        manifest["boot_snippet"]["source"].as_str().unwrap()
    );
    assert!(
        index["entry"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["path"].as_str() == Some(&snippet))
    );
    assert!(document(&root.join(snippet)).contains(&format!("{SLOT}/{CARD}")));
    let card = slot
        .join(skills[0]["path"].as_str().unwrap())
        .join("SKILL.md");
    assert_eq!(card, slot.join(CARD));
    let text = document(&card);
    let (_, link) = text
        .split_once("[First run](")
        .expect("first-run card link");
    let (reference, _) = link.split_once(')').unwrap();
    let guide = document(&card.parent().unwrap().join(reference));
    for term in [
        "1.4.8",
        "missing-tool",
        "pin-mismatch",
        "unknown-integration",
        "destination-conflict",
        ".specify/feature.json",
        ".specify/init-options.json",
        "specs/",
        "speckit/1.4",
        "1.4.5",
    ] {
        assert!(guide.contains(term), "first run omits {term}");
    }
    // Follow the documented probe with an absolute tool path; never search PATH or invoke init.
    let query = guide
        .split('`')
        .skip(1)
        .step_by(2)
        .find_map(|code| code.strip_prefix("<specify-executable> "))
        .expect("version probe");
    assert_eq!(query, "version");
    let probe = |exe: &Path| Command::new(exe).current_dir(root).arg(query).output();
    assert_eq!(
        probe(&root.join("absent-executable")).unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
    assert_eq!(
        snapshot(target),
        before,
        "missing-tool discovery changed checkout"
    );
    let found = probe(&version_fixture(root)).unwrap();
    assert!(found.status.success());
    assert_eq!(
        String::from_utf8(found.stdout).unwrap().trim(),
        "CLI Version: 1.4.8"
    );
    // Inspect existing upstream choices in place; do not activate the integration.
    let options: serde_json::Value =
        serde_json::from_str(&document(&target.join(".specify/init-options.json"))).unwrap();
    assert_eq!(options["integration"], "codex");
    assert!(
        target
            .join(".agents/skills/speckit-plan/SKILL.md")
            .is_file()
    );
    assert!(target.join("specs/001-export/spec.md").is_file());
    assert_eq!(
        snapshot(target),
        before,
        "pinned discovery changed checkout"
    );
}
