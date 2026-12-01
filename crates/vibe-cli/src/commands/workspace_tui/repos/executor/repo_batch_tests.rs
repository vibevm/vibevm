use super::*;
use std::{cell::RefCell, collections::BTreeMap};
fn fixture() -> (RegistrySection, ActionTarget) {
    let manifest = vibe_core::manifest::Manifest::parse_str("[project]\nname='fixture'\nversion='1.0.0'\n[[registry]]\nname='demo'\nurl='https://example.test/fixture'\n").unwrap();
    let mut registry = manifest.registries[0].clone();
    registry.r#type = Some(vibe_core::manifest::RegistryType::Spot);
    registry.spot = Some(vibe_core::spot::SpotRegistryConfig {
        carrier: None,
        registry: Default::default(),
        data: None,
        depth: None,
        account: None,
        repo_id: Some("fixture".into()),
        key_ref: None,
    });
    let target = ActionTarget {
        repo: registry.name.clone(),
        registry_identity: super::super::super::actions::registry_identity(&registry),
        is_spot: true,
        enabled: true,
        scope: "user".into(),
        ..Default::default()
    };
    (registry, target)
}
#[test]
fn minimal_order_and_explicit_empty_about() {
    let (registry, target) = fixture();
    let batch = vec![
        ActionKind::EditSettings.pending(
            target.clone(),
            BTreeMap::from([
                ("title".into(), "New title".into()),
                ("about".into(), "".into()),
                ("depth".into(), "0".into()),
                ("account".into(), "other".into()),
            ]),
        ),
        ActionKind::Toggle.pending(target, BTreeMap::new()),
    ];
    let steps = prepare(&batch, registry).unwrap();
    let commands: Vec<_> = steps.iter().map(|s| s.args[2].as_str()).collect();
    assert_eq!(
        commands,
        ["set-meta", "set-depth", "set-account", "local-disable"]
    );
    assert!(
        steps[0]
            .args
            .windows(2)
            .any(|p| p[0] == "--about" && p[1].is_empty())
    );
}
#[test]
fn own_mutations_pass_but_external_rebinding_stops_batch() {
    let (registry, target) = fixture();
    let batch = vec![ActionKind::EditSettings.pending(
        target,
        BTreeMap::from([
            ("depth".into(), "42".into()),
            ("account".into(), "other".into()),
        ]),
    )];
    for tamper in [false, true] {
        let current = RefCell::new(registry.clone());
        let mut writes = 0;
        let result = execute(
            &batch,
            |_| Ok(current.borrow().clone()),
            |args| {
                writes += 1;
                let mut r = current.borrow_mut();
                if args[2] == "set-depth" {
                    r.spot.as_mut().unwrap().depth = Some(42);
                }
                if args[2] == "set-account" {
                    r.spot.as_mut().unwrap().account = Some("other".into());
                }
                if tamper {
                    r.spot.as_mut().unwrap().registry.url = Some("changed destination".into());
                }
                Ok(())
            },
        );
        assert_eq!(result.is_err(), tamper);
        assert_eq!(writes, if tamper { 1 } else { 2 });
    }
}
#[test]
fn failure_never_runs_following_command() {
    let (registry, target) = fixture();
    let batch = vec![ActionKind::EditSettings.pending(
        target,
        BTreeMap::from([
            ("depth".into(), "42".into()),
            ("account".into(), "other".into()),
        ]),
    )];
    let mut writes = 0;
    assert!(
        execute(
            &batch,
            |_| Ok(registry.clone()),
            |_| {
                writes += 1;
                bail!("mock failure")
            }
        )
        .is_err()
    );
    assert_eq!(writes, 1);
}
