use super::super::actions::ActionTarget;
use super::*;
#[test]
fn publish_and_destructive_actions_use_the_expected_cli_grammar() {
    use ActionKind::*;
    use clap::Parser;
    let t = ActionTarget {
        repo: "demo".into(),
        coordinate: Some("org.demo/pkg@1.2.3".into()),
        peer_id: Some("peer_42".into()),
        is_spot: true,
        enabled: true,
        scope: "global".into(),
        ..Default::default()
    };
    for (kind, inputs) in [
        (
            Publish,
            vec![
                ("package_dir", "."),
                ("replace", "true"),
                ("delete_old", "true"),
            ],
        ),
        (DeleteRemote, vec![("confirm", "true")]),
        (RemoveVersion, vec![("confirm", "true")]),
        (Install, vec![("target", "global"), ("refresh", "true")]),
    ] {
        let a = kind.pending(
            t.clone(),
            inputs
                .into_iter()
                .map(|(k, v)| (k.into(), v.into()))
                .collect(),
        );
        let calls = build(&a).unwrap();
        assert_eq!(calls.len(), 1);
        let args = &calls[0];
        assert!(
            crate::cli::Cli::try_parse_from(
                std::iter::once("vibe").chain(args.iter().map(String::as_str))
            )
            .is_ok()
        );
        if kind == Publish {
            assert_eq!(
                args,
                &[
                    "registry",
                    "spot",
                    "pkg",
                    "publish",
                    "demo",
                    ".",
                    "--replace",
                    "--delete-old"
                ]
            );
        }
    }
    assert!(build(&DeleteRemote.pending(t, Default::default())).is_err());
}

fn target() -> ActionTarget {
    ActionTarget {
        repo: "demo".into(),
        is_spot: true,
        scope: "global".into(),
        peer_id: Some("peer_42".into()),
        ..Default::default()
    }
}
fn inputs(pairs: &[(&str, &str)]) -> std::collections::BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}
#[test]
fn remote_delete_uses_selection_not_an_editable_peer() {
    let calls = build(&ActionKind::DeleteRemote.pending(
        target(),
        inputs(&[("confirm", "true"), ("confirm_peer", "peer_wrong")]),
    ))
    .unwrap();
    assert_eq!(calls[0].last().map(String::as_str), Some("peer_42"));
    let mut missing = target();
    missing.peer_id = None;
    assert!(
        build(&ActionKind::DeleteRemote.pending(missing, inputs(&[("confirm", "true")]))).is_err()
    );
}
#[test]
fn gc_preview_is_default_and_prune_requires_verified_plan() {
    let calls = build(&ActionKind::Gc.pending(target(), Default::default())).unwrap();
    assert_eq!(calls[0].last().map(String::as_str), Some("--dry-run"));
    assert!(
        build(&ActionKind::Gc.pending(target(), inputs(&[("prune", "true"), ("confirm", "true")])))
            .is_err()
    );
    let mut values = inputs(&[("prune", "true"), ("confirm", "true")]);
    values.insert("expected_plan".into(), "a".repeat(64));
    let calls = build(&ActionKind::Gc.pending(target(), values)).unwrap();
    assert!(calls[0].iter().any(|arg| arg == "--expected-plan"));
    assert!(calls[0].iter().any(|arg| arg == "--yes"));
}
#[test]
fn multi_step_tasks_preserve_order_and_noninteractive_grammar() {
    use clap::Parser;
    let calls = build(&ActionKind::InfoAndLink.pending(target(), Default::default())).unwrap();
    assert_eq!(
        calls
            .iter()
            .map(|call| call[2].as_str())
            .collect::<Vec<_>>(),
        ["info", "link"]
    );
    let calls = build(&ActionKind::EditSettings.pending(
        target(),
        inputs(&[("title", "Example"), ("depth", "10"), ("account", "work")]),
    ))
    .unwrap();
    assert_eq!(
        calls
            .iter()
            .map(|call| call[2].as_str())
            .collect::<Vec<_>>(),
        ["set-meta", "set-depth", "set-account"]
    );
    for mut call in calls {
        noninteractive(&mut call);
        assert!(
            crate::cli::Cli::try_parse_from(
                ["vibe".to_string(), "--json".to_string()]
                    .into_iter()
                    .chain(call)
            )
            .is_ok()
        );
    }
    for mut call in [
        vec!["registry", "spot", "add", "demo", "https://t.me/example"],
        vec!["registry", "spot", "import", "demo", "access.zip"],
        vec![
            "registry",
            "spot",
            "share",
            ".",
            "--post",
            "https://t.me/example",
        ],
        vec![
            "registry",
            "spot",
            "pkg",
            "delete-messages",
            "demo",
            "org.demo/pkg@1.2.3",
        ],
        vec!["install", "org.demo/pkg@=1.2.3", "--global"],
    ]
    .map(|args| args.into_iter().map(String::from).collect::<Vec<_>>())
    {
        noninteractive(&mut call);
        assert!(
            crate::cli::Cli::try_parse_from(
                ["vibe".to_string(), "--json".to_string()]
                    .into_iter()
                    .chain(call)
            )
            .is_ok()
        );
    }
}
