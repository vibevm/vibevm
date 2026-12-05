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

const ENHANCED: &str = "vibevm/vibedeps/org.vibevm.speckit.vibespeckit/1.0.0";
const BOOT: &str = "vibevm/vibespecs/boot";

// Follow the owner#page reference found in the fragment, never a path in the registry.
fn role_page(root: &Path, lock: &toml::Table, fragment: &str, owner: &str) -> io::Result<String> {
    let text = fs::read_to_string(root.join(fragment))?;
    let link = text
        .split_once("<code>flow:")
        .unwrap()
        .1
        .split_once("</code>")
        .unwrap()
        .0;
    let (coordinate, page) = link.split_once('#').unwrap();
    assert_eq!(coordinate, owner);
    assert!(
        Path::new(page)
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
    );
    let (group, name) = coordinate.split_once('/').unwrap();
    let mut matching = lock["package"].as_array().unwrap().iter().filter(|p| {
        p["kind"].as_str() == Some("flow")
            && p["group"].as_str() == Some(group)
            && p["name"].as_str() == Some(name)
    });
    let version = matching.next().expect("provider missing from lock")["version"]
        .as_str()
        .unwrap();
    assert!(matching.next().is_none(), "ambiguous owner {owner}");
    fs::read_to_string(
        root.join(format!("vibevm/vibedeps/{group}.{name}/{version}"))
            .join(page),
    )
}

#[test]
fn w3_enhanced_boot_keeps_bindings_inert() {
    let registry = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vibevm/vibepacks")
        .canonicalize()
        .unwrap();
    for (wr, mup) in [(false, false), (true, false), (false, true), (true, true)] {
        let user = UserScratch::new();
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        let roles = [
            (
                wr,
                "org.vibevm.world/working-rules",
                "1.0.15",
                "23a-working-rules.xml",
                "# Working arrangements",
            ),
            (
                mup,
                "org.vibevm.world/multi-user-planning",
                "1.0.14",
                "23b-multi-user-planning.xml",
                "# Steward parallel {#root}",
            ),
        ];
        let mut manifest = String::from(
            "[project]\ngroup='org.example'\nname='consumer'\nversion='1.0.0'\n[requires.packages]\n'flow:org.vibevm.speckit/vibespeckit'='=1.0.0'\n",
        );
        for (installed, owner, version, _, _) in roles {
            if installed {
                manifest.push_str(&format!("'flow:{owner}'='={version}'\n"));
            }
        }
        fs::write(root.join("vibe.toml"), &manifest).unwrap();
        let sentinel = format!("{BOOT}/90-user.md");
        fs::create_dir_all(root.join(BOOT)).unwrap();
        fs::write(root.join(&sentinel), "# Keep these instructions\n").unwrap();
        make_checkout(root);
        let protected = ["specs", ".specify", ".agents/skills/speckit-plan"];
        let before = protected.map(|dir| snapshot(&root.join(dir)));
        let install = user
            .vibe()
            .current_dir(root)
            .args(["--offline", "install", "--assume-yes", "--registry"])
            .arg(&registry)
            .output()
            .unwrap();
        assert!(install.status.success(), "{install:?}");
        assert_eq!(before, protected.map(|dir| snapshot(&root.join(dir))));
        assert_eq!(
            document(&root.join("vibe.toml")),
            manifest,
            "install selected a process or altered source policy"
        );
        let lock: toml::Table = toml::from_str(&document(&root.join("vibe.lock"))).unwrap();
        assert!(!root.join(SLOT).exists(), "enhanced flow pulled classic");
        let provider: toml::Table =
            toml::from_str(&document(&root.join(ENHANCED).join("vibe.toml"))).unwrap();
        assert!(!provider.contains_key("bootstrap") && !provider.contains_key("process"));
        for binding in ["project-binding", "local-binding"] {
            assert!(
                root.join(ENHANCED)
                    .join(format!("templates/{binding}.template.md"))
                    .is_file()
            );
            for base in [root, &user.settings] {
                for entry in walkdir::WalkDir::new(base).into_iter().filter_entry(|e| {
                    ![
                        root.join("vibevm/vibedeps"),
                        root.join(".vibe/cache"),
                        user.settings.join("cache"),
                    ]
                    .contains(&e.path().to_owned())
                }) {
                    let entry = entry.unwrap();
                    assert!(
                        !entry.file_name().to_string_lossy().starts_with(binding),
                        "activated binding at {}",
                        entry.path().display()
                    );
                }
            }
        }
        let index_path = root.join(BOOT).join("INDEX.md");
        let index_bytes = document(&index_path);
        let index: toml::Table = toml::from_str(&index_bytes).unwrap();
        let paths: Vec<_> = index["entry"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["path"].as_str().unwrap())
            .collect();
        assert!(paths.contains(&sentinel.as_str()));
        assert_eq!(
            document(&root.join(sentinel)),
            "# Keep these instructions\n"
        );
        let main = format!("{ENHANCED}/{BOOT}/23-flow-vibespeckit.xml");
        let ordinary = document(&root.join(&main));
        assert!(ordinary.contains(&format!("{ENHANCED}/README.md")));
        assert!(
            document(&root.join(ENHANCED).join("README.md"))
                .contains("references/feature-evidence-contract.md")
        );
        assert!(
            root.join(ENHANCED)
                .join("references/feature-evidence-contract.md")
                .is_file()
        );
        let mut expected = vec![main];
        for (installed, owner, _, file, heading) in roles {
            let fragment = format!("{ENHANCED}/{BOOT}/{file}");
            if installed {
                let page = role_page(root, &lock, &fragment, owner).unwrap();
                assert!(
                    page.lines().any(|line| line == heading),
                    "wrong role page for {owner}"
                );
                expected.push(fragment);
            } else {
                assert!(!ordinary.contains(owner));
                assert!(!lock["package"].as_array().unwrap().iter().any(|p| owner
                    == format!(
                        "{}/{}",
                        p["group"].as_str().unwrap(),
                        p["name"].as_str().unwrap()
                    )));
            }
        }
        assert_eq!(
            paths
                .iter()
                .filter(|p| p.starts_with(&format!("{ENHANCED}/")))
                .copied()
                .collect::<Vec<_>>(),
            expected
        );
        if wr && mup {
            // Replace only the disposable consumer's fragment, even if its file was hard-linked.
            let fragment = &expected[1];
            let path = root.join(fragment);
            let broken = document(&path)
                .replace("#rules/protocol.md</code>", "#rules/no-such-page.md</code>");
            fs::remove_file(&path).unwrap();
            fs::write(&path, broken).unwrap();
            assert_eq!(
                role_page(root, &lock, fragment, roles[0].1)
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::NotFound
            );
            assert_eq!(document(&index_path), index_bytes);
        }
    }
}
