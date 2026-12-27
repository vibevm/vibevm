#![deny(unsafe_code)]
mod common;
mod foreign_consent;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use common::UserScratch;
use serde_json::Value;
use vibe_agent_projection::activation::ActivationIntent;
use vibe_agent_projection::agents::Scope;
use vibe_agent_projection::pkgskill::{DeclaredSkillFilter, prepare_declared_skill_projection};
use vibe_wire::generated::package_skill::e3::receipt::PackageSkillReceipt;

const LOADERS: &[&str] = &["claude", "opencode", "codex", "qwen-code", "pi", "agy"];
const SKIPPED: &[&str] = &["cursor", "claude-desktop", "hermes"];

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .map(|entry| {
            let entry = entry.unwrap();
            let bytes = entry
                .file_type()
                .is_file()
                .then(|| fs::read(entry.path()).unwrap());
            (entry.into_path(), bytes)
        })
        .collect()
}

fn check_reports(user: &UserScratch, root: &Path, verb: &str, mode: &str, status: &str) {
    let output = foreign_consent::approve(
        &mut user
            .vibe()
            .args([
                "skill", verb, "--scope", "project", "--agent", "all", "--json", mode, "--path",
            ])
            .arg(root),
    )
    .output()
    .unwrap();
    assert!(output.status.success(), "{output:?}");
    let document: Value = serde_json::from_slice(&output.stdout).unwrap();
    let rows = document["results"].as_array().unwrap();
    for &alias in LOADERS.iter().chain(SKIPPED) {
        let mut matches = rows.iter().filter(|row| row["agent"] == alias);
        let row = matches
            .next()
            .unwrap_or_else(|| panic!("missing {alias}: {rows:?}"));
        assert!(matches.next().is_none(), "duplicate {alias}");
        if SKIPPED.contains(&alias) {
            assert_eq!(row["status"], "skipped", "{alias}");
            assert_eq!(row.get("path"), Some(&Value::Null), "{alias}");
        } else {
            assert_eq!(row["status"], status, "{alias}");
        }
    }
}

#[test]
fn all_project_aliases_skip_unsupported_loaders() {
    let user = UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    fs::write(
        root.join("vibe.toml"),
        r#"[package]
group = "org.example"
name = "field-notes"
kind = "tool"
version = "0.1.0"
authors = ["Test"]
license = "UPL-1.0"
description = "Local notebook"
keywords = ["notes"]

[[skill]]
name = "outline"
path = "source"
"#,
    )
    .unwrap();
    let body = b"# Outline\nList the headings in this notebook.\n";
    fs::create_dir(root.join("source")).unwrap();
    fs::write(root.join("source/SKILL.md"), body).unwrap();
    let sibling = root.join(".agents/skills/personal/notes.txt");
    fs::create_dir_all(sibling.parent().unwrap()).unwrap();
    fs::write(&sibling, b"private notes\r\n").unwrap();

    let before = snapshot(root);
    check_reports(&user, root, "install", "--dry-run", "would-create");
    assert_eq!(snapshot(root), before);
    check_reports(&user, root, "install", "--yes", "created");
    let target = root.join(".agents/skills/outline");
    assert_eq!(fs::read(target.join("SKILL.md")).unwrap(), body);

    let receipt = root.join(".vibe/package-skills.toml");
    let installed = fs::read(&receipt).unwrap();
    let prepare = |alias| {
        prepare_declared_skill_projection(
            root,
            &DeclaredSkillFilter::new(&[], Some(alias)),
            Scope::Project,
        )
        .unwrap()
    };
    let all = prepare("all");
    let intent = ActivationIntent {
        enabled: false,
        actor: Some("editor".into()),
        provenance: "test:pause-outline".into(),
    };
    all.activation_intent(&intent, false).unwrap();
    assert_eq!(fs::read(&receipt).unwrap(), installed);
    all.activation_intent(&intent, true).unwrap();
    let retained = fs::read(&receipt).unwrap();
    let parsed: PackageSkillReceipt =
        toml::from_str(std::str::from_utf8(&retained).unwrap()).unwrap();
    let [binding] = parsed.binding.as_slice() else {
        panic!("expected one skill binding")
    };
    assert_eq!(binding.skill, "outline");
    let expected = LOADERS.iter().copied().collect::<BTreeSet<_>>();
    let owned = binding
        .target
        .iter()
        .flat_map(|t| t.agents.iter().map(String::as_str))
        .collect::<BTreeSet<_>>();
    assert_eq!(owned, expected);
    let expected_intents = LOADERS
        .iter()
        .map(|&alias| (alias.to_owned(), intent.clone()))
        .collect::<BTreeMap<_, _>>();
    assert_eq!(binding.activation, expected_intents);
    let unsupported = prepare("hermes");
    for retain in [false, true] {
        unsupported.activation_intent(&intent, retain).unwrap();
        assert_eq!(fs::read(&receipt).unwrap(), retained);
    }

    let before = snapshot(root);
    check_reports(&user, root, "uninstall", "--dry-run", "would-remove");
    assert_eq!(snapshot(root), before);
    check_reports(&user, root, "uninstall", "--yes", "removed");
    assert!(!target.exists());
    assert_eq!(fs::read(sibling).unwrap(), b"private notes\r\n");
}
