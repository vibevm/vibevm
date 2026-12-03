//! Installed working-rules routers for ordinary and planning consumers.

use specmark::spec;
use std::{collections::BTreeSet, fs, path::Path, process::Command};
use vibe_test_support::UserScratch;

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-094#NEON-WORKING-RULES-1014");

const OLD_TREE: &str = "8f9c45cb6a79bc8fd4a314d63260b032a123927c";
const SLOT: &str = "vibevm/vibedeps/org.vibevm.world.working-rules/1.0.14";
const MAIN: &str = "vibevm/vibespecs/boot/13-flow-working-rules.xml";
const EXT: &str = "vibevm/vibespecs/boot/13a-planning-extension.xml";
const MANIFEST: &str = r#"[project]
group="org.demo"
name="neon"
version="1.0.0"
[requires.packages]
"flow:org.vibevm.world/working-rules"="=1.0.14"
"#;

fn git(dir: &Path, args: &[&str]) -> Vec<u8> {
    let result = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(result.status.success(), "git {args:?}: {result:?}");
    result.stdout
}

fn files(root: &Path, dir: &Path, names: &mut BTreeSet<String>) {
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            files(root, &path, names);
        } else {
            assert!(kind.is_file(), "not a regular release file: {path:?}");
            names.insert(
                path.strip_prefix(root)
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .replace('\\', "/"),
            );
        }
    }
}

fn assert_old_release(old: &Path) {
    let tree = String::from_utf8(git(
        old,
        &["ls-tree", "-r", "--full-tree", "--name-only", OLD_TREE],
    ))
    .unwrap();
    let mut actual = BTreeSet::new();
    files(old, old, &mut actual);
    assert_eq!(actual, tree.lines().map(str::to_owned).collect());
    for path in actual {
        let pinned = git(old, &["cat-file", "blob", &format!("{OLD_TREE}:{path}")]);
        assert_eq!(
            fs::read(old.join(&path)).unwrap(),
            pinned,
            "changed 1.0.13 file: {path}"
        );
    }
}

fn assert_installed_boot(root: &Path, old: &Path, planning: bool) {
    let index = fs::read_to_string(root.join("vibevm/vibespecs/boot/INDEX.md")).unwrap();
    let index: toml::Table = toml::from_str(&index).unwrap();
    let paths: Vec<_> = index["entry"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["path"].as_str().unwrap())
        .collect();
    let main = format!("{SLOT}/{MAIN}");
    let extension = format!("{SLOT}/{EXT}");
    let mut routers = vec![main.as_str()];
    if planning {
        routers.push(extension.as_str());
    }
    assert_eq!(
        paths
            .iter()
            .copied()
            .filter(|p| p.starts_with(SLOT))
            .collect::<Vec<_>>(),
        routers
    );

    let mut assembled = String::new();
    for path in paths {
        assert!(!path.contains("/rules/"), "role page on boot lane: {path}");
        assembled.push_str(&fs::read_to_string(root.join(path)).unwrap());
        assembled.push('\n');
    }
    assert!(
        !assembled.to_ascii_lowercase().contains("neon"),
        "Neon text on boot lane"
    );
    assert!(assembled.contains(&format!("`{SLOT}/rules/`")));
    for page in [
        "protocol.md",
        "decomposing.md",
        "lead-bounded.md",
        "worker.md",
    ] {
        assert!(assembled.contains(&format!("`{page}`")));
        assert!(
            root.join(SLOT).join("rules").join(page).is_file(),
            "missing {page}"
        );
    }
    let url = format!("{SLOT}/rules/with-multi-user-planning.md");
    assert_eq!(assembled.contains(&url), planning);
    assert_eq!(assembled.contains("COMPLETION-LIST-IS-THE-PLAN"), planning);
    if planning {
        assert!(root.join(url).is_file());
    }

    for fragment in [MAIN, EXT] {
        let expected = fs::read_to_string(old.join(fragment))
            .unwrap()
            .replace("/1.0.12/rules/", "/1.0.14/rules/");
        assert_eq!(
            fs::read_to_string(root.join(SLOT).join(fragment)).unwrap(),
            expected,
            "changed router: {fragment}"
        );
    }
}

#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-094#NEON-WORKING-RULES-1014")]
fn installed_role_paths() {
    let registry = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vibevm/vibepacks")
        .canonicalize()
        .unwrap();
    let old = registry.join("org.vibevm.world/working-rules/v1.0.13");
    assert_old_release(&old);
    for planning in [false, true] {
        let scratch = UserScratch::new();
        let consumer = tempfile::tempdir().unwrap();
        let mut manifest = String::from(MANIFEST);
        if planning {
            manifest.push_str("\"flow:org.vibevm.world/multi-user-planning\"=\"=1.0.13\"\n");
        }
        fs::write(consumer.path().join("vibe.toml"), manifest).unwrap();
        let installed = scratch
            .vibe()
            .current_dir(consumer.path())
            .args(["--offline", "install", "--assume-yes", "--registry"])
            .arg(&registry)
            .output()
            .unwrap();
        assert!(installed.status.success(), "{installed:?}");
        assert_installed_boot(consumer.path(), &old, planning);
    }
}
