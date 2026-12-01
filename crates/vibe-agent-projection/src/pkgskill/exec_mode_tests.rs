use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use crate::pkgskill::{DeclaredSkillFilter, project_declared_skills_project_scope};

fn project_with_script() -> tempfile::TempDir {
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
agents = ["claude"]
"#,
    )
    .unwrap();
    let skill = project.path().join("skills/demo");
    fs::create_dir_all(skill.join("scripts")).unwrap();
    fs::write(skill.join("SKILL.md"), b"demo body").unwrap();
    let script = skill.join("scripts/run.sh");
    fs::write(&script, "#!/bin/sh\necho ok\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o644)).unwrap();
    project
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn projected_shebang_script_is_owner_executable_and_markdown_is_not() {
    let project = project_with_script();
    let reports =
        project_declared_skills_project_scope(project.path(), &DeclaredSkillFilter::all(), false)
            .unwrap();
    assert_eq!(reports[0].status, "created");
    let skill = project.path().join(".claude/skills/demo");
    assert_eq!(mode(&skill.join("scripts/run.sh")), 0o755);
    assert_eq!(mode(&skill.join("SKILL.md")) & 0o111, 0);
}

#[test]
fn reinstall_restores_a_lost_execute_bit_as_an_update() {
    let project = project_with_script();
    let install = || {
        project_declared_skills_project_scope(project.path(), &DeclaredSkillFilter::all(), false)
            .unwrap()
    };
    assert_eq!(install()[0].status, "created");
    let script = project.path().join(".claude/skills/demo/scripts/run.sh");
    fs::set_permissions(&script, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(install()[0].status, "updated");
    assert_eq!(mode(&script), 0o755);
    assert_eq!(install()[0].status, "unchanged");
}

#[test]
fn write_snapshot_marks_only_shebang_files_executable() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("t");
    let files = BTreeMap::from([
        ("run.sh".to_owned(), b"#!/bin/sh\n".to_vec()),
        ("SKILL.md".to_owned(), b"body".to_vec()),
    ]);
    crate::pkgskill::snapshot::write_snapshot(&target, &files).unwrap();
    assert_eq!(mode(&target.join("run.sh")), 0o755);
    assert_eq!(mode(&target.join("SKILL.md")) & 0o111, 0);
}
