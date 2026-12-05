use super::*;
use std::collections::BTreeMap;
use std::fs;

fn files(entries: &[(&str, &str)]) -> BTreeMap<String, Vec<u8>> {
    entries
        .iter()
        .map(|(key, text)| ((*key).into(), text.as_bytes().to_vec()))
        .collect()
}

fn missing(file: &str, reference: &str) -> UnresolvedReference {
    UnresolvedReference {
        skill: "demo".into(),
        file: file.into(),
        reference: reference.into(),
    }
}

#[test]
fn one_dangling_script_reference_warns_once() {
    let root = tempfile::tempdir().unwrap();
    let tree = files(&[
        (
            "SKILL.md",
            "---\nname: demo\n---\nRun `scripts/run.sh --json`, then `scripts/missing.sh`.\nSee [docs](https://example.com/a/b.md) and [guide](references/guide.md).\n",
        ),
        ("scripts/run.sh", "#!/bin/sh\n"),
        (
            "references/guide.md",
            "Back to [skill](../SKILL.md) and [run](../scripts/run.sh).\n",
        ),
    ]);
    assert_eq!(
        scan_unresolved("demo", &tree, root.path()),
        vec![missing("SKILL.md", "scripts/missing.sh")]
    );
}

#[test]
fn edition_exemption_preserves_explicit_file_references() {
    let root = tempfile::tempdir().unwrap();
    let tree = files(&[
        ("inline.md", "Use `openspec/2.2`."),
        ("other-edition.md", "Use `speckit/1.4`."),
        ("header.md", "---\nedition: openspec/2.2\n---\n"),
        ("link.md", "[Edition](openspec/2.2#details)"),
        ("dot.md", "Read `./openspec/2.2`."),
        ("docs/parent.md", "Read `../openspec/2.2`."),
        ("unknown.md", "Use `openspec/9.9`."),
        ("missing.md", "Run `scripts/missing.sh`."),
        ("existing.md", "Run `scripts/check.sh`."),
        ("scripts/check.sh", ""),
    ]);
    assert_eq!(
        scan_unresolved("demo", &tree, root.path()),
        vec![
            missing("docs/parent.md", "../openspec/2.2"),
            missing("dot.md", "./openspec/2.2"),
            missing("link.md", "openspec/2.2"),
            missing("missing.md", "scripts/missing.sh"),
            missing("unknown.md", "openspec/9.9"),
        ]
    );
}

#[test]
fn frontmatter_script_and_project_root_resolution() {
    let root = tempfile::tempdir().unwrap();
    let memory = root.path().join(".specify/memory");
    fs::create_dir_all(&memory).unwrap();
    fs::write(memory.join("constitution.md"), "rules").unwrap();
    let tree = files(&[(
        "references/cmd/plan.md",
        "---\nscripts:\n  sh: scripts/bash/check.sh --json\n---\nRead `.specify/memory/constitution.md`.\n",
    )]);
    assert_eq!(
        scan_unresolved("demo", &tree, root.path()),
        vec![missing("references/cmd/plan.md", "scripts/bash/check.sh")]
    );
}

#[test]
fn fenced_urls_absolute_and_placeholder_tokens_are_ignored() {
    let root = tempfile::tempdir().unwrap();
    let tree = files(&[(
        "SKILL.md",
        "```sh\nscripts/in-fence.sh\n```\nUse `/usr/bin/env.sh`, `~/x/y.sh`, `specs/<feature>/plan.md`, `$ROOT/a/b.sh` and `https://h/x/y.sh`.\n",
    )]);
    assert!(scan_unresolved("demo", &tree, root.path()).is_empty());
}

#[test]
fn non_markdown_files_are_not_scanned() {
    let root = tempfile::tempdir().unwrap();
    let tree = files(&[("scripts/run.sh", "see `lib/missing.sh`")]);
    assert!(scan_unresolved("demo", &tree, root.path()).is_empty());
}

#[test]
fn projection_reports_each_skill_once_across_agents() {
    let project = tempfile::tempdir().unwrap();
    fs::write(
        project.path().join("vibe.toml"),
        r#"[package]
group = "org.example"
name = "demo"
kind = "tool"
version = "0.1.0"
authors = ["Fixture"]
license = "UPL-1.0"
description = "fixture"
keywords = ["fixture"]

[[skill]]
name = "demo"
path = "skills/demo"
agents = ["claude", "opencode"]
"#,
    )
    .unwrap();
    let skill = project.path().join("skills/demo");
    fs::create_dir_all(&skill).unwrap();
    fs::write(skill.join("SKILL.md"), "Run `scripts/missing.sh`.\n").unwrap();
    let plan = crate::pkgskill::prepare_declared_skill_projection(
        project.path(),
        &crate::pkgskill::DeclaredSkillFilter::all(),
        crate::agents::Scope::Project,
    )
    .unwrap();
    assert_eq!(
        plan.unresolved_references().unwrap(),
        vec![missing("SKILL.md", "scripts/missing.sh")]
    );
}
