mod common;

use common::library::LibraryProject;
use common::wire::{conforms, documents};
use serde_json::Value;
use vibe_wire::generated::{
    closure_diff_report::ClosureDiffReport, skill_list_report::SkillListReport,
    skill_projection_report::SkillProjectionReport,
};

fn install_diff(project: &LibraryProject) -> Value {
    let mut diffs = documents(&project.install_wal())
        .into_iter()
        .filter(|doc| doc["command"] == "install:closure-diff");
    let diff = diffs.next().expect("install emits a closure diff");
    assert!(
        diffs.next().is_none(),
        "install emitted multiple closure diffs"
    );
    conforms::<ClosureDiffReport>(&diff);
    diff
}

#[test]
fn library_skill_verbs_and_closure_diff_conform() {
    let project = LibraryProject::new();
    let added = install_diff(&project);
    assert!(!added["added"].as_array().unwrap().is_empty());
    let unchanged = install_diff(&project);
    assert_eq!(unchanged["unchanged"], true);

    let path = project.path();
    let list = serde_json::from_str(&project.run(&["skill", "list", "--path", path])).unwrap();
    conforms::<SkillListReport>(&list);
    assert_eq!(list["count"], 1);

    for verb in ["install", "uninstall"] {
        let stdout = project.run(&[
            "skill",
            verb,
            "--path",
            path,
            "--agent",
            "claude",
            "--scope",
            "project",
            "--offline",
        ]);
        let report = serde_json::from_str(&stdout).unwrap();
        conforms::<SkillProjectionReport>(&report);
        assert_eq!(report["count"], 1, "skill {verb}");
    }
}
