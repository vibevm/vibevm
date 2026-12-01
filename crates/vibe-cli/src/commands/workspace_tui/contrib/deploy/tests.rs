use super::*;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn fixture(base: &Path, name: &str, target: &Path) -> DeployRequest {
    let directory = base.join(name);
    std::fs::create_dir(&directory).unwrap();
    std::fs::write(
        directory.join("vibe.toml"),
        format!("[package]\nname='{name}'\ngroup='org.example'\nversion='1.0.0'\nkind='flow'\nlicense='UPL-1.0'\n"),
    )
    .unwrap();
    DeployRequest {
        package_id: name.into(),
        directory,
        settings: PublishSettings {
            targets: vec![PublishTarget::Local {
                path: target.to_string_lossy().into(),
            }],
            ..Default::default()
        },
        inline_text: String::new(),
    }
}

#[test]
fn groups_only_supplied_staged_packages_and_revalidates_inputs() {
    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join("registry");
    std::fs::create_dir(&target).unwrap();
    let one = fixture(tmp.path(), "one", &target);
    let two = fixture(tmp.path(), "two", &target);
    let _unstaged = fixture(tmp.path(), "unstaged", &target);
    let plan = DeployPlan::build(vec![one.clone(), two]).unwrap();
    assert_eq!(plan.package_count(), 2);
    assert_eq!(plan.groups.len(), 1);
    assert_eq!(plan.groups[0].packages.len(), 2);
    assert_eq!(plan.meta_updates(), 0);
    plan.revalidate().unwrap();
    std::fs::write(one.directory.join("vibe.toml"), "not a manifest").unwrap();
    assert!(plan.revalidate().is_err());
}

#[test]
fn missing_target_reports_exact_package_for_focus() {
    let tmp = tempfile::tempdir().unwrap();
    let mut request = fixture(tmp.path(), "missing", tmp.path());
    request.settings.targets.clear();
    let err = DeployPlan::build(vec![request]).err().unwrap();
    assert_eq!(err.package_id.as_deref(), Some("missing"));
    assert!(err.message.contains("[e]"));
}

#[test]
fn independent_local_target_has_no_alias_fallback() {
    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join("independent");
    std::fs::create_dir(&target).unwrap();
    let request = fixture(tmp.path(), "one", &target);
    let plan = DeployPlan::build(vec![request]).unwrap();
    let declaration = plan.groups[0].target.registry();
    assert_eq!(
        declaration.url,
        target.canonicalize().unwrap().to_string_lossy()
    );
    assert_eq!(
        declaration.effective_type(),
        vibe_core::manifest::RegistryType::Localdir
    );
}

#[test]
fn two_targets_remain_distinct_and_duplicate_targets_are_deduplicated() {
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a");
    let b = tmp.path().join("b");
    std::fs::create_dir(&a).unwrap();
    std::fs::create_dir(&b).unwrap();
    let mut request = fixture(tmp.path(), "one", &a);
    request
        .settings
        .targets
        .push(request.settings.targets[0].clone());
    request.settings.targets.push(PublishTarget::Local {
        path: b.to_string_lossy().into(),
    });
    let plan = DeployPlan::build(vec![request]).unwrap();
    assert_eq!(plan.groups.len(), 2);
    assert!(plan.groups.iter().all(|g| g.packages.len() == 1));
}

#[test]
fn local_destination_rejects_spot_options_instead_of_ignoring_them() {
    let tmp = tempfile::tempdir().unwrap();
    let mut request = fixture(tmp.path(), "one", tmp.path());
    request.settings.zip = true;
    assert!(
        DeployPlan::build(vec![request])
            .err()
            .unwrap()
            .message
            .contains("Spot")
    );
}

#[test]
fn backend_delay_cap_is_validated_without_clamping_the_confirmed_value() {
    let tmp = tempfile::tempdir().unwrap();
    let mut request = fixture(tmp.path(), "one", tmp.path());
    request.settings.max_ms = 60_001;
    assert!(DeployPlan::build(vec![request]).is_err());
}

#[test]
fn confirmation_defaults_cancel_and_requires_explicit_deploy_button_enter() {
    let tmp = tempfile::tempdir().unwrap();
    let request = fixture(tmp.path(), "one", tmp.path());
    let plan = DeployPlan::build(vec![request]).unwrap();
    let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
    let mut modal = DeployConfirmation::new(plan.clone());
    assert!(matches!(
        modal.key(key(KeyCode::Enter)),
        DeployDecision::Cancel
    ));
    let mut modal = DeployConfirmation::new(plan);
    assert!(matches!(
        modal.key(key(KeyCode::Char('P'))),
        DeployDecision::Stay
    ));
    assert!(matches!(modal.key(key(KeyCode::Tab)), DeployDecision::Stay));
    assert!(matches!(
        modal.key(key(KeyCode::Enter)),
        DeployDecision::Deploy(_)
    ));
    assert!(matches!(
        modal.key(key(KeyCode::Enter)),
        DeployDecision::Cancel
    ));
}

#[test]
fn batch_json_uses_absolute_paths_and_per_item_settings() {
    let tmp = tempfile::tempdir().unwrap();
    let mut request = fixture(tmp.path(), "one", tmp.path());
    request.settings.replace = true;
    let plan = DeployPlan::build(vec![request]).unwrap();
    let json = plan.groups[0].batch_manifest();
    assert_eq!(json["items"].as_array().unwrap().len(), 1);
    assert!(Path::new(json["items"][0]["package_dir"].as_str().unwrap()).is_absolute());
    assert_eq!(json["items"][0]["replace"], true);
    assert!(json["items"][0]["message"].is_null());
}
