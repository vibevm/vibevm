#![deny(unsafe_code)]
#[path = "../foreign_consent/mod.rs"]
mod foreign_consent;
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILLS");

use serde_json::{Value, json};
use std::{fs, path::Path};
use vibe_agent_projection::{
    agents::Scope,
    pkgskill::{DeclaredSkillFilter, prepare_declared_skill_projection},
};
use vibe_core::{Group, manifest::Manifest};
use vibe_test_support::UserScratch;
use vibe_workspace::vibedeps::slot_abs_path;

pub(super) fn json(cmd: &mut assert_cmd::Command) -> Value {
    serde_json::from_slice(&cmd.assert().success().get_output().stdout).unwrap()
}

pub(super) fn project_skill(
    root: &Path,
    user: &UserScratch,
    name: &str,
    reference: &str,
) -> (String, String) {
    let group = Group::parse("org.vibevm.world").unwrap();
    let slot = slot_abs_path(root, &group, "vibesdd", &"1.0.14".parse().unwrap());
    let manifest = Manifest::read(slot.join("vibe.toml")).unwrap();
    let mut rows = manifest.skills.iter().filter(|s| s.name == name);
    let row = rows.next().unwrap();
    assert!(rows.next().is_none());
    row.validate().unwrap();
    assert_eq!(row.path, Path::new("vibevm/vibespecs/skills").join(name));
    assert!(!row.description.as_deref().unwrap().trim().is_empty());
    let report = |args: &[&str]| {
        let mut cmd = user.vibe();
        json(foreign_consent::approve(
            cmd.current_dir(root).args(["--json", "skill"]).args(args),
        ))
    };
    let list = report(&["list"]);
    let skills = list["skills"].as_array().unwrap();
    let mut owners = skills.iter().filter(|s| s["name"] == name);
    let owner = owners.next().unwrap();
    assert_eq!(owner["package"], "org.vibevm.world/vibesdd");
    assert!(owners.next().is_none());
    let plan = prepare_declared_skill_projection(
        root,
        &DeclaredSkillFilter::new(&[name.to_owned()], Some("claude")),
        Scope::Project,
    )
    .unwrap();
    assert!(plan.unresolved_references().unwrap().is_empty());
    let install = report(&[
        "install", "--agent", "claude", "--scope", "project", "--skill", name, "--yes",
    ]);
    assert_eq!(install["results"][0]["skill"], name);
    assert_eq!(install["unresolved_references"], json!([]));
    let read = |file: &str| {
        let projected = root.join(".claude/skills").join(name).join(file);
        assert!(fs::symlink_metadata(&projected).unwrap().is_file());
        let bytes = fs::read(projected).unwrap();
        assert_eq!(bytes, fs::read(slot.join(&row.path).join(file)).unwrap());
        String::from_utf8(bytes).unwrap()
    };
    let skill = read("SKILL.md");
    let target = format!("references/{reference}");
    let recipe = read(&target);
    assert_eq!(skill.matches("](").count(), 1);
    assert!(skill.contains(&format!("]({target})")));
    assert!(!recipe.contains("]("));
    (skill, recipe)
}
