//! Conversion failures keep legacy spec documents intact and are reported by install.

mod common;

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

fn install(name: &str, flags: &[&str]) -> Output {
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
