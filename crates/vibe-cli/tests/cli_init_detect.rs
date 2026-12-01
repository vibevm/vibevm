use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};
use tempfile::TempDir;
use vibe_test_support::UserScratch;

fn fixture(files: &[(&str, &str)]) -> TempDir {
    let root = tempfile::tempdir().unwrap();
    for (name, body) in files {
        let path = root.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
    root
}

fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut entries = BTreeMap::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_str()
                .unwrap()
                .replace('\\', "/");
            if entry.file_type().unwrap().is_dir() {
                entries.insert(format!("{rel}/"), vec![]);
                dirs.push(path);
            } else {
                entries.insert(rel, fs::read(path).unwrap());
            }
        }
    }
    entries
}

fn plan(user: &UserScratch, dir: &Path) -> Value {
    let out = user
        .vibe()
        .args(["init", "--detect-stack", "--plan-only", "--json", "--path"])
        .arg(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn rust_stack() -> Value {
    json!([{"coordinate":"org.vibevm.ai-native/rust-ai-native", "name":"rust-ai-native", "evidence":["Cargo.toml"]}])
}

#[test]
fn detect_scan_reports_root_marker_and_writes_nothing() {
    let user = UserScratch::new();
    let root = fixture(&[
        (
            "Cargo.toml",
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
        ),
        ("CLAUDE.md", "# Notes\nmine\n"),
        ("src/main.rs", "fn main() {}\n"),
    ]);
    let before = snapshot(root.path());
    let doc = plan(&user, root.path());
    assert_eq!(snapshot(root.path()), before);
    assert_eq!(doc["ok"], true);
    assert_eq!(doc["command"], "init");
    assert_eq!(doc["plan_only"], true);
    assert_eq!(doc["stacks"], rust_stack());
    assert_eq!(doc["skipped"], json!([]));
    assert_eq!(doc["assumptions"], json!([]));
}

#[test]
fn detect_scan_reads_one_level_below_only_without_root_marker() {
    let user = UserScratch::new();
    let nested = fixture(&[
        ("web/package.json", "{}\n"),
        ("node_modules/package.json", "{}\n"),
        ("target/Cargo.toml", "[package]\n"),
        ("docs/readme.txt", "x\n"),
        ("docs/deep/go.mod", "module demo\n"),
    ]);
    let doc = plan(&user, nested.path());
    assert_eq!(
        doc["stacks"],
        json!([{"coordinate":"org.vibevm.ai-native/typescript-ai-native", "name":"typescript-ai-native", "evidence":["web/package.json"]}])
    );
    assert_eq!(
        doc["assumptions"],
        json!([
            "package.json without tsconfig.json is read as TypeScript; a plain JavaScript project also gets typescript-ai-native"
        ])
    );
    let mixed = fixture(&[("Cargo.toml", "[package]\n"), ("site/package.json", "{}\n")]);
    assert_eq!(plan(&user, mixed.path())["stacks"], rust_stack());
}
