mod common;

use common::library::{LibraryProject, WAL_PIN};
use common::wire::{conforms, documents};
use serde_json::Value;
use vibe_wire::generated::{
    extensions_report::ExtensionsReport, init_report::InitReport, install::e2::plan::InstallPlan,
    install_report::InstallReport, uninstall_report::UninstallReport, update_report::UpdateReport,
};

fn single(stdout: &str) -> Value {
    let [doc]: [Value; 1] = documents(stdout)
        .try_into()
        .unwrap_or_else(|docs: Vec<Value>| {
            panic!("expected one document, got {}: {stdout}", docs.len())
        });
    doc
}

#[test]
fn library_project_verbs_conform_to_their_registered_formats() {
    let project = LibraryProject::new();
    let path = project.path();
    conforms::<InitReport>(&single(&project.init));
    let plan = project.run(&[
        "install",
        WAL_PIN,
        "--path",
        path,
        "--offline",
        "--plan-only",
    ]);
    conforms::<InstallPlan>(&single(&plan));

    let (mut saw_plan, mut saw_install) = (false, false);
    for doc in documents(&project.install_wal()) {
        match doc["command"].as_str() {
            Some("install:plan") => {
                conforms::<InstallPlan>(&doc);
                saw_plan = true;
            }
            Some("install") => {
                conforms::<InstallReport>(&doc);
                saw_install = true;
            }
            _ => (),
        }
    }
    assert!(saw_plan, "install did not emit its plan");
    assert!(saw_install, "install did not emit its report");

    let mut tree = single(&project.run(&["tree", "--path", path]));
    let object = tree.as_object_mut().expect("tree report is an object");
    for key in ["ok", "command", "invoked_by", "unattended"] {
        object.remove(key);
    }
    let schema =
        serde_json::from_str(include_str!("../resources/package-tree.schema.v1.json")).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let errors: Vec<_> = validator
        .iter_errors(&tree)
        .map(|e| format!("{} @ {}", e, e.instance_path()))
        .collect();
    assert!(errors.is_empty(), "tree report: {}", errors.join("\n"));

    conforms::<ExtensionsReport>(&single(&project.run(&["extensions", "--path", path])));
    conforms::<UpdateReport>(&single(&project.run(&[
        "update",
        "--all",
        "--path",
        path,
        "--offline",
    ])));
    conforms::<UninstallReport>(&single(&project.run(&[
        "uninstall",
        "org.vibevm.world/wal",
        "--path",
        path,
        "--offline",
    ])));
}

#[test]
fn the_contract_oracle_refuses_an_undeclared_member() {
    let project = LibraryProject::new();
    let mut doc = single(&project.init);
    doc["undeclared"] = Value::Bool(true);
    assert!(std::panic::catch_unwind(|| conforms::<InitReport>(&doc)).is_err());
}
