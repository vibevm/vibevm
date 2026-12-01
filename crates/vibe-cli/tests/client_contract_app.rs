#![cfg(target_os = "linux")]

mod common;

use common::app_registry::{AppRegistry, ok};
use common::library::LIBRARY_RUN;
use common::wire::{conforms, documents};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use vibe_wire::generated::{
    application_alternatives::ApplicationAlternatives, application_describe::ApplicationDescribe,
    application_errors::ApplicationErrors, application_launchers_all::ApplicationLaunchersAll,
    application_list::ApplicationList, application_outdated::ApplicationOutdated,
    application_plan::ApplicationPlan, application_removal::ApplicationRemoval,
    application_report::ApplicationReport, application_revision::ApplicationRevision,
    application_running::ApplicationRunning, application_runs::ApplicationRuns,
    application_work::ApplicationWork, apps_manifest::AppsManifest, progress_event::ProgressEvent,
    transfers_listing::TransfersListing,
};

const EDITOR: &str = "org.example/editor";
const OPTION: &str = r#"[[installer_options.steps]]
id = "place"
title = "Place the payload"
kind = "copy"
from = "payload"

[[installer_options.launchers]]
id = "edit"
name = "Editor"
executable = "$app_bin/edit"
kind = "command"
default = true
"#;

fn fixture() -> AppRegistry {
    let apps = AppRegistry::new();
    let package = apps.package("editor", "1.0.0", "editor", OPTION);
    apps.script(&package, "edit", "EDIT_RAN");
    apps
}

fn one(apps: &AppRegistry, args: &[&str]) -> (Value, String) {
    let output = apps.vibe(args);
    let stdout = ok(&output);
    let [doc]: [Value; 1] = documents(&stdout)
        .try_into()
        .unwrap_or_else(|docs: Vec<Value>| {
            panic!(
                "{args:?}: expected one stdout document, got {}: {stdout}",
                docs.len()
            )
        });
    (doc, String::from_utf8(output.stderr).unwrap())
}

fn read<T: DeserializeOwned + Serialize>(apps: &AppRegistry, args: &[&str]) {
    conforms::<T>(&one(apps, args).0);
}

fn run(apps: &AppRegistry, args: &[&str]) {
    let mut args = args.to_vec();
    args.extend(LIBRARY_RUN);
    let (doc, stderr) = one(apps, &args);
    conforms::<ApplicationReport>(&doc);

    let mut events = stderr.lines().filter(|line| !line.is_empty()).peekable();
    assert!(
        events.peek().is_some(),
        "{args:?}: no progress events on stderr"
    );
    for line in events {
        let event = serde_json::from_str(line)
            .unwrap_or_else(|e| panic!("{args:?}: invalid progress event: {e}: {line}"));
        conforms::<ProgressEvent>(&event);
    }
}

#[test]
fn library_application_verbs_conform_to_their_registered_formats() {
    let apps = fixture();
    let registry = apps.registry();
    let r = registry.to_str().unwrap();
    read::<ApplicationDescribe>(
        &apps,
        &["app", "describe", EDITOR, "--registry", r, "--json"],
    );
    read::<ApplicationPlan>(&apps, &["app", "plan", EDITOR, "--registry", r, "--json"]);
    run(&apps, &["install", "-g", EDITOR, "--registry", r]);
    read::<ApplicationList>(&apps, &["app", "list", "--json"]);
    read::<ApplicationLaunchersAll>(&apps, &["app", "launchers", "--all", "--json"]);
    read::<ApplicationRevision>(&apps, &["app", "launchers", "--revision", "--json"]);
    read::<ApplicationRunning>(&apps, &["app", "running", "--json"]);
    read::<ApplicationOutdated>(&apps, &["app", "outdated", "--json"]);
    read::<ApplicationRuns>(&apps, &["app", "runs", EDITOR, "--json"]);
    read::<ApplicationWork>(&apps, &["app", "work", "--json"]);
    read::<ApplicationErrors>(&apps, &["app", "errors", "--json"]);
    read::<AppsManifest>(&apps, &["app", "export", "--json"]);
    read::<ApplicationAlternatives>(&apps, &["app", "alternatives", "editor", "--json"]);
    read::<ApplicationRemoval>(&apps, &["uninstall", "-g", EDITOR, "--plan-only", "--json"]);
    run(&apps, &["update", "-g", EDITOR, "--registry", r]);
    read::<TransfersListing>(&apps, &["transfers", "--json"]);
    run(&apps, &["uninstall", "-g", EDITOR]);
}

#[test]
fn library_installer_options_conform() {
    let apps = fixture();
    let registry = apps.registry();
    let (doc, _) = one(
        &apps,
        &[
            "app",
            "installers",
            EDITOR,
            "--registry",
            registry.to_str().unwrap(),
            "--json",
        ],
    );
    conforms::<vibe_wire::generated::application_installer_options::ApplicationInstallerOptions>(
        &doc,
    );
    let installer = doc
        .pointer("/platforms/0/architectures/0/installers/0")
        .and_then(Value::as_object)
        .expect("the editor fixture has an installer");
    assert!(
        !installer.contains_key("portable"),
        "an undeclared portable flag must be omitted: {installer:?}"
    );
}
