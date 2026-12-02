//! `vibe app list --json` shows the configuration choice an installation was installed with.
#![cfg(target_os = "linux")]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-069#INSTALLED-CHOICES");
mod common;
use common::app_registry::{AppRegistry, ok};
use serde_json::json;
use std::fs;

#[test]
fn app_list_shows_the_installed_choice_with_labels() {
    let registry = AppRegistry::new();
    let option = format!(
        "result={{external='{}'}}\n[[installer_options.configuration.features]]\nid='standard'\nname='Standard'\n[[installer_options.configuration.features]]\nid='baseline'\nname='Baseline'\n[[installer_options.configuration.groups]]\nmode='choice'\nid='build'\nname='Build'\ncardinality='zero-or-one'\nmembers=['standard','baseline']\ndefaults=['standard']\n[[installer_options.steps]]\nid='setup'\ntitle='Setup'\nkind='shell'\ncommand='true'\n",
        registry.root.path().display()
    );
    registry.package("choice-list", "1.0.0", "choice-list", &option);
    let input = registry.root.path().join("input.json");
    fs::write(
        &input,
        r#"{"protocol":"vibe-configuration-input/1","input":{"intent":{"policy":"require-selection","defaultFeatures":true,"features":[],"selections":{"build":{"intent":"exact","members":["baseline"]}},"parameters":{}},"disabledFeatures":[]}}"#,
    )
    .unwrap();
    ok(&registry.app(
        &["install", "-g"],
        "org.example/choice-list",
        &[
            "--configuration-input",
            input.to_str().unwrap(),
            "--json",
            "--offline",
            "--unattended",
        ],
    ));
    assert_eq!(
        registry.listed("org.example/choice-list@1.0.0")["choices"],
        json!([{"group": "build", "name": "Build", "selected": [{"id": "baseline", "name": "Baseline"}]}])
    );
}
