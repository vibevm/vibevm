//! Conversion failures keep legacy spec documents intact and are reported by install.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Output;

use common::UserScratch;
use serde_json::Value;

fn file_url(path: &Path) -> String {
    format!("file:///{}", path.to_string_lossy().replace('\\', "/"))
}

fn write_package(registry: &Path, name: &str, boot: &str) {
    let dir = registry.join("org.example").join(name).join("v1.0.0");
    let snippet = common::boot_rel(&format!("{name}.md"));
    let boot_path = dir.join(&snippet);
    fs::create_dir_all(boot_path.parent().unwrap()).unwrap();
    fs::write(dir.join("vibe.toml"), format!(
        "[package]\ngroup = \"org.example\"\nname = \"{name}\"\nkind = \"flow\"\nversion = \"1.0.0\"\n\n[boot_snippet]\nsource = \"{snippet}\"\n"
    )).unwrap();
    fs::write(boot_path, boot).unwrap();
}

fn fixture() -> (UserScratch, tempfile::TempDir, tempfile::TempDir) {
    let user = UserScratch::new();
    let outer = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let registry = outer.path().join("registry");
    write_package(&registry, "legacy", "# Legacy\n\nlegacy rule.\n");
    write_package(&registry, "clean", "# Clean\n\nclean rule.\n");
    fs::write(
        registry
            .join("org.example/legacy/v1.0.0")
            .join(common::spec_rel("PROP-001.md")),
        "# H {#h}\n\n@fact:DUP one\n\n@fact:DUP two\n",
    )
    .unwrap();
    fs::write(
        user.settings.join("registry.toml"),
        format!(
            "[[registry]]\nname = \"machine\"\nurl = \"{}\"\n",
            file_url(&registry)
        ),
    )
    .unwrap();
    user.init_project(project.path());
    let manifest = project.path().join("vibe.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    fs::write(
        manifest,
        text.replacen("[project]\n", "[project]\nspec_format = \"xml\"\n", 1),
    )
    .unwrap();
    (user, outer, project)
}

fn install(name: &str, flags: &[&str]) -> Output {
    let (user, _registry, project) = fixture();
    user.vibe()
        .args(flags)
        .args([
            "install",
            &format!("org.example/{name}"),
            "--assume-yes",
            "--path",
        ])
        .arg(project.path())
        .assert()
        .success()
        .get_output()
        .clone()
}

fn install_document(output: &Output) -> Value {
    serde_json::Deserializer::from_slice(&output.stdout)
        .into_iter::<Value>()
        .map(Result::unwrap)
        .find(|doc| doc["command"] == "install")
        .expect("install report")
}

#[test]
fn json_report_names_the_unconverted_spec_document() {
    let output = install("legacy", &["--json"]);
    let doc = install_document(&output);
    let rows = doc["conversion_fallbacks"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row["package"], "org.example/legacy");
    assert_eq!(row["version"], "1.0.0");
    assert_eq!(row["file"], common::spec_rel("PROP-001.md"));
    assert_eq!(row["kept_format"], "markdown");
    assert!(row["reason"].as_str().unwrap().contains("twice"), "{row}");
    assert!(!String::from_utf8_lossy(&output.stderr).contains("kept as Markdown"));
}

#[test]
fn human_output_warns_kept_as_markdown() {
    let output = install("legacy", &[]);
    let warning = format!(
        "org.example/legacy@1.0.0: {} kept as Markdown (conversion failed:",
        common::spec_rel("PROP-001.md")
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(stderr.matches(&warning).count(), 1, "{stderr}");
    assert!(!String::from_utf8_lossy(&output.stdout).contains(&warning));
}

#[test]
fn clean_package_reports_no_conversion_fallbacks() {
    let report = install_document(&install("clean", &["--json"]));
    assert!(report.get("conversion_fallbacks").is_none(), "{report}");
}

/// Every project file and directory except `.vibe/`, where the lifecycle
/// engine journals each run — a failed run included, which is a record the
/// operator needs, not a change the install made to the project.
fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let rel = path.strip_prefix(root).unwrap().display().to_string();
            if rel == ".vibe" {
                continue;
            }
            if path.is_dir() {
                out.insert(format!("{rel}/"), Vec::new());
                walk(root, &path, out);
            } else {
                out.insert(rel, fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

/// Only the paths and the first differing one, so a failure reads as a diff
/// rather than two byte dumps.
fn describe_difference(
    before: &BTreeMap<String, Vec<u8>>,
    after: &BTreeMap<String, Vec<u8>>,
) -> String {
    let changed: Vec<&String> = before
        .keys()
        .chain(after.keys())
        .filter(|path| before.get(*path) != after.get(*path))
        .collect();
    format!("paths that differ: {changed:?}")
}

#[test]
fn strict_conversion_refuses_and_leaves_the_project_untouched() {
    let (user, _registry, project) = fixture();
    let before = snapshot(project.path());
    let output = user
        .vibe()
        .args([
            "install",
            "org.example/legacy",
            "--strict-conversion",
            "--assume-yes",
            "--path",
        ])
        .arg(project.path())
        .output()
        .unwrap();
    let message = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!output.status.success(), "{message}");
    assert!(message.contains("PROP-001.md"), "{message}");
    assert!(message.contains("--strict-conversion"), "{message}");
    let after = snapshot(project.path());
    assert!(before == after, "{}", describe_difference(&before, &after));
}
