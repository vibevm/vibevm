use super::*;
use crate::commands::workspace_tui::repos::actions::ActionTarget;
use std::collections::BTreeMap;

fn action(kind: ActionKind, pairs: &[(&str, &str)]) -> PendingAction {
    kind.pending(
        ActionTarget {
            repo: "demo".into(),
            coordinate: Some("org.demo/pkg@1.2.3".into()),
            registry_identity: Some("a".repeat(64)),
            is_spot: true,
            enabled: true,
            scope: "user".into(),
            ..Default::default()
        },
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
    )
}
fn manifest(root: &Path, version: &str) {
    std::fs::create_dir_all(root.join("package")).unwrap();
    std::fs::write(root.join("package/vibe.toml"), format!(
        "[package]\ngroup = \"org.demo\"\nname = \"pkg\"\nversion = \"{version}\"\nkind = \"feat\"\n"
    )).unwrap();
}
#[test]
fn minimal_commands_keep_order_and_explicit_empty_clears() {
    let root = tempfile::tempdir().unwrap();
    let caption = action(ActionKind::EditCaption, &[("message", "")]);
    let meta = action(ActionKind::UpdateMeta, &[("description", "")]);
    for batch in [
        vec![caption.clone()],
        vec![meta.clone()],
        vec![caption, meta],
    ] {
        let commands = prepare(&batch, root.path()).unwrap();
        assert_eq!(commands.len(), batch.len());
        for (command, action) in commands.iter().zip(&batch) {
            let flag = if action.parts().0 == ActionKind::EditCaption {
                "--message"
            } else {
                "--description"
            };
            assert!(command.windows(2).any(|p| p[0] == flag && p[1].is_empty()));
        }
    }
}
#[test]
fn preflight_rejects_bad_shapes_and_destinations_before_dispatch() {
    let root = tempfile::tempdir().unwrap();
    let caption = action(ActionKind::EditCaption, &[("message", "hello")]);
    let meta = action(ActionKind::UpdateMeta, &[("description", "updated")]);
    let mut batches = vec![
        vec![],
        vec![meta.clone(), caption.clone()],
        vec![caption.clone(), caption.clone()],
        vec![action(ActionKind::Gc, &[])],
        vec![action(ActionKind::UpdateMeta, &[])],
        vec![action(ActionKind::UpdateMeta, &[("image", "")])],
        vec![action(
            ActionKind::EditCaption,
            &[("message", ""), ("message_file", "caption.md")],
        )],
    ];
    for field in [
        "repo",
        "scope",
        "identity",
        "coordinate",
        "spot",
        "enabled",
        "missing_identity",
    ] {
        let mut bad = meta.clone();
        let PendingAction::UpdateMeta(values) = &mut bad else {
            panic!()
        };
        match field {
            "repo" => values.target.repo = "other".into(),
            "scope" => values.target.scope = "project".into(),
            "identity" => values.target.registry_identity = Some("b".repeat(64)),
            "missing_identity" => values.target.registry_identity = None,
            "coordinate" => values.target.coordinate = Some("org.demo/pkg@1.2.4".into()),
            "spot" => values.target.is_spot = false,
            "enabled" => values.target.enabled = false,
            _ => panic!(),
        }
        batches.push(vec![caption.clone(), bad]);
    }
    for batch in batches {
        let mut calls = 0;
        assert!(
            execute(
                &batch,
                root.path(),
                |_| Ok(()),
                |_| {
                    calls += 1;
                    Ok(())
                }
            )
            .is_err()
        );
        assert_eq!(calls, 0);
    }
    for invalid in [
        "org.demo/pkg",
        "org.demo/pkg@*",
        "org.demo/pkg@=1.2.3",
        "org.demo/pkg@1.2",
    ] {
        let mut bad = action(ActionKind::UpdateMeta, &[("description", "updated")]);
        let PendingAction::UpdateMeta(values) = &mut bad else {
            panic!()
        };
        values.target.coordinate = Some(invalid.into());
        assert!(prepare(&[bad], root.path()).is_err());
    }
}
#[test]
fn replacement_checks_root_relative_manifest_and_rechecks_before_send() {
    let root = tempfile::tempdir().unwrap();
    manifest(root.path(), "1.2.3");
    let publish = action(
        ActionKind::Publish,
        &[("package_dir", "package"), ("replace", "true")],
    );
    assert!(prepare(std::slice::from_ref(&publish), root.path()).is_ok());
    let mut sent = 0;
    assert!(
        execute(
            &[publish],
            root.path(),
            |_| {
                manifest(root.path(), "2.0.0");
                Ok(())
            },
            |_| {
                sent += 1;
                Ok(())
            }
        )
        .is_err()
    );
    assert_eq!(sent, 0);
    let no_replace = action(ActionKind::Publish, &[("package_dir", "package")]);
    assert!(prepare(&[no_replace], root.path()).is_err());
}
#[test]
fn failures_never_retry_and_declaration_is_checked_each_step() {
    let root = tempfile::tempdir().unwrap();
    let batch = vec![
        action(ActionKind::EditCaption, &[("message", "hello")]),
        action(ActionKind::UpdateMeta, &[("description", "updated")]),
    ];
    let mut sent = 0;
    let mut checked = 0;
    assert!(
        execute(
            &batch,
            root.path(),
            |_| {
                checked += 1;
                Ok(())
            },
            |_| {
                sent += 1;
                if sent == 2 {
                    anyhow::bail!("failure")
                } else {
                    Ok(())
                }
            }
        )
        .is_err()
    );
    assert_eq!((sent, checked), (2, 4));
    sent = 0;
    checked = 0;
    assert!(
        execute(
            &batch,
            root.path(),
            |_| {
                checked += 1;
                if checked == 4 {
                    anyhow::bail!("declaration changed")
                } else {
                    Ok(())
                }
            },
            |_| {
                sent += 1;
                Ok(())
            }
        )
        .is_err()
    );
    assert_eq!(sent, 1);
}
#[test]
fn arbitrary_ignored_fields_are_rejected() {
    let root = tempfile::tempdir().unwrap();
    let mut values = BTreeMap::new();
    values.insert("message".into(), "hello".into());
    values.insert("delete_old".into(), "true".into());
    let target = action(ActionKind::EditCaption, &[])
        .parts()
        .1
        .target
        .clone();
    assert!(
        prepare(
            &[ActionKind::EditCaption.pending(target, values)],
            root.path()
        )
        .is_err()
    );
}
