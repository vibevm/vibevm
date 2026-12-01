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

#[test]
fn share_and_export_file_messages_follow_cli_grammar() {
    use clap::Parser;
    for (kind, pairs) in [
        (
            ActionKind::Share,
            vec![
                ("post", "https://t.me/example"),
                ("message_file", "caption.md"),
            ],
        ),
        (
            ActionKind::Export,
            vec![
                ("post", "https://t.me/example"),
                ("message_file", "caption.md"),
            ],
        ),
        (ActionKind::Export, vec![("path", "access.zip")]),
    ] {
        let calls = build(&kind.pending(target(), inputs(&pairs))).unwrap();
        let mut call = calls[0].clone();
        noninteractive(&mut call);
        assert!(
            crate::cli::Cli::try_parse_from(
                std::iter::once("vibe").chain(call.iter().map(String::as_str))
            )
            .is_ok()
        );
        assert_eq!(
            call.iter().any(|a| a == "--message-file"),
            pairs.iter().any(|(key, _)| *key == "message_file")
        );
    }
    for kind in [ActionKind::Share, ActionKind::Export] {
        assert!(
            build(&kind.pending(
                target(),
                inputs(&[
                    ("post", "https://t.me/example"),
                    ("message", ""),
                    ("message_file", "caption.md")
                ])
            ))
            .is_err()
        );
    }
    for pair in [("message", ""), ("message_file", "caption.md")] {
        assert!(
            build(&ActionKind::Export.pending(target(), inputs(&[("path", "access.zip"), pair])))
                .is_err()
        );
    }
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

#[test]
fn torrent_create_arguments_cover_all_modes_and_optional_tracker() {
    for mode in ["raw", "plain", "encrypted"] {
        for tracker in [None, Some("udp://127.0.0.1:7070/announce")] {
            let mut values = inputs(&[
                ("alias", "demo"),
                ("title", "Demo"),
                ("mode", mode),
                ("kind", "private-channel"),
                ("data_transport", "torrent"),
            ]);
            if let Some(tracker) = tracker {
                values.insert("tracker".into(), tracker.into());
            }
            let calls =
                build(&ActionKind::CreateSpot.pending(ActionTarget::default(), values)).unwrap();
            let args = &calls[0];
            assert!(args.iter().any(|a| a == "--torrent"));
            assert_eq!(args.iter().any(|a| a == "--tracker"), tracker.is_some());
            if let Some(tracker) = tracker {
                assert!(
                    args.windows(2)
                        .any(|p| p[0] == "--tracker" && p[1] == tracker)
                );
            }
            assert_eq!(args.iter().any(|a| a == "--raw"), mode == "raw");
            assert_eq!(args.iter().any(|a| a == "--plain"), mode == "plain");
        }
    }
    for transport in [None, Some("telegram")] {
        let mut values = inputs(&[
            ("alias", "demo"),
            ("title", "Demo"),
            ("mode", "raw"),
            ("kind", "private-channel"),
        ]);
        if let Some(transport) = transport {
            values.insert("data_transport".into(), transport.into());
        }
        let calls = build(&ActionKind::CreateSpot.pending(ActionTarget::default(), values.clone()))
            .unwrap();
        assert!(
            !calls[0]
                .iter()
                .any(|a| a == "--torrent" || a == "--tracker")
        );
        values.insert("tracker".into(), "https://example.test/announce".into());
        assert!(build(&ActionKind::CreateSpot.pending(ActionTarget::default(), values)).is_err());
    }
}
