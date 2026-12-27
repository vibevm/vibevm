#![deny(unsafe_code)]
use serde_json::json;
use std::{fs, sync::mpsc};
use vibe_wt::{
    cards::*, disk_scan, lifetime::cleanup::*, lineage, metadata, ops_sleep::lifecycle as life,
    sparse, standby,
};
#[test]
fn policy_wire_rejects_malformed_and_never_converts_archive() {
    let mut p = Policy::default();
    p.global.inactive = true;
    p.global.action = Action::Archive;
    let mut v = serde_json::to_value(p).unwrap();
    let parse = |v: &serde_json::Value| Policy::parse(&serde_json::to_vec(v).unwrap(), false);
    let (p, n) = parse(&v).unwrap();
    assert_eq!(n, [Refusal::ArchiveUnsupported("global".into())]);
    assert!(!p.global.inactive);
    assert_eq!(p.global.action, Action::Archive);
    for bad in [json!(0), json!(3651), json!("2"), json!(null)] {
        v["global"]["inactive_days"] = bad;
        assert!(parse(&v).is_err());
    }
    v["global"]["inactive_days"] = json!(2);
    v["global"]["other"] = json!(false);
    assert!(parse(&v).is_err());
    assert!(parse(&json!({})).is_err())
}
#[test]
fn all_members_and_siblings_are_required() {
    let mut p = Policy::default();
    p.global.merged = true;
    let mut c = Candidate {
        id: "h:a".into(),
        members: ["one", "two"]
            .map(|repo| Member {
                repo: repo.into(),
                git_verified: true,
                merged: true,
                ..Default::default()
            })
            .to_vec(),
        ..Default::default()
    };
    let evaluate = |c: &Candidate, now| {
        evaluate_cleanup_plan(std::slice::from_ref(c), &p, now, false).remove(0)
    };
    assert_eq!(evaluate(&c, 3599999).decision, Err(Hold::Recent));
    let approved = evaluate(&c, 3600000);
    assert_eq!(approved.decision, Ok(Action::Delete));
    c.members[1].git_verified = false;
    let changed = evaluate(&c, 3600000);
    assert_eq!(changed.decision, Err(Hold::UnknownGit));
    assert!(changed.escalated_since(&approved));
    c.members[1].holds.extend([Hold::Dirty, Hold::GitLocked]);
    assert_eq!(evaluate(&c, 3600000).decision, Err(Hold::GitLocked));
    c.members.pop();
    c.siblings.push("remote:b".into());
    assert_eq!(evaluate(&c, 3600000).decision, Err(Hold::Sibling));
}
#[test]
fn locked_rows_under_all_only() {
    let locks = [Hold::StoppedWsl, Hold::GitLocked].into();
    assert_eq!(picker(true, &locks), Picker::Locked(Hold::StoppedWsl));
    assert_eq!(picker(false, &locks), Picker::Hidden);
    assert_eq!(
        picker(true, &[Hold::Root, Hold::GitLocked].into()),
        Picker::Hidden
    );
}
#[test]
fn scope_pane_retirement_and_admission() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path();
    let key = life::Workspace {
        host: "here".into(),
        id: "foo".into(),
    };
    let pane = |id: &str| life::Pane {
        workspace: key.clone(),
        pane: id.into(),
        session: "session".into(),
    };
    let panes = [pane("first"), pane("second")];
    assert!(life::admit(path, &panes, |_| false).unwrap().is_err());
    assert!(life::sleeping(path, &key).unwrap().is_empty());
    life::admit(path, &panes, |_| true).unwrap().unwrap();
    life::retire(path, &panes[1]).unwrap();
    assert_eq!(life::sleeping(path, &key).unwrap(), [pane("first")]);
    let permit = life::enter(&key, life::Operation::Sleep, 1).unwrap();
    life::reopen(&key);
    assert!(!permit.may_suspend());
    assert!(life::enter(&key, life::Operation::Delete, 2).is_err());
}
#[test]
fn sparse_paths_and_worktree_config() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let dirs = sparse::normalize(&["./src//a/".into(), "src\\a".into(), ".".into()]).unwrap();
    assert_eq!(dirs, ["src/a"]);
    for bad in ["C:/x", "../src", "./C:x", "/absolute", "a/ b", "x/../y"] {
        assert!(sparse::normalize(&[bad.into()]).is_err());
    }
    sparse::save(p, None, " first ", &dirs).unwrap();
    assert!(sparse::save(p, None, "FIRST", &dirs).is_err());
    let g = p.join(".git");
    fs::create_dir_all(g.join("info")).unwrap();
    fs::write(g.join("info/sparse-checkout"), "/*").unwrap();
    fs::write(
        g.join("config.worktree"),
        "[core]\nsparseCheckout = \"on\" # hi",
    )
    .unwrap();
    fs::write(g.join("config"), "[extensions]\nworktreeconfig=false").unwrap();
    assert!(!sparse::detected(p));
    fs::write(g.join("config"), "[EXTENSIONS]\nworktreeConfig").unwrap();
    assert!(sparse::detected(p));
}
#[test]
fn standby_expiry_measured_from_ready() {
    let p = standby::Pool::default();
    p.reserve("a".into(), "x".into(), "main".into(), 0, true, false)
        .unwrap();
    p.ready("a", "x".as_ref(), "abc".into(), 600000).unwrap();
    assert!(p.expire(899999).is_empty());
    let mut discarded = false;
    assert_eq!(
        p.claim(
            "a",
            "main",
            "abc",
            900000,
            false,
            |_, _| panic!(),
            |_| discarded = true
        )
        .unwrap_err(),
        standby::Miss::NotArmed
    );
    assert!(discarded);
    assert!(p.evict("a").is_none());
}
#[test]
fn cards_are_bounded_and_read_only() {
    let facts = json!({"workspace":{"name":" ab "},"constructor":123});
    let expr = Expression::compile("len(trim(workspace.name)) == 2 ? upper(workspace.name) : null")
        .unwrap();
    assert_eq!(expr.evaluate(&facts), json!(" AB "));
    assert_eq!(
        Expression::compile("constructor ?? missing.x")
            .unwrap()
            .evaluate(&facts),
        json!(null)
    );
    for bad in [
        "evil()",
        "a[0]",
        "a=3",
        "trim()",
        "",
        "a b",
        &"!".repeat(2049),
    ] {
        assert!(Expression::compile(bad).is_err());
    }
    assert!(
        Template::parse(br#"{"version":1,"facts_version":1,"root":{"element":"Text","extra":1}}"#)
            .is_none()
    );
    assert!(Template::parse(br#"{"version":1,"facts_version":1,"root":{"element":"Text","props":{"title":"=workspace.name"}}}"#).is_some());
}
#[test]
fn waiting_page_and_finished_turn_win() {
    let a = |rank, finished| Agent {
        mark: "x".into(),
        rank,
        finished,
        ..Default::default()
    };
    let rows = [
        a(Rank::Review, None),
        a(Rank::WaitingPage, None),
        Agent {
            quiet: true,
            ..a(Rank::Attention, None)
        },
    ];
    assert_eq!(representative(&rows).unwrap().rank, Rank::WaitingPage);
    let rows = [
        a(Rank::Attention, Some(1)),
        Agent {
            started: 999,
            ..a(Rank::Attention, None)
        },
    ];
    assert_eq!(representative(&rows).unwrap().finished, Some(1));
}
#[test]
fn revision_and_verified_ancestors() {
    let key = |id: &str| lineage::Key {
        installation: "local".into(),
        host: "local".into(),
        workspace: id.into(),
        instance: "v1".into(),
    };
    let mut g = lineage::Graph::default();
    g.saved(lineage::Domain::Other);
    assert!(g.query(Some(0)).1.is_none());
    g.reparent(key("a"), Some(key("b")), Some(None)).unwrap();
    assert_eq!(
        g.reparent(key("b"), Some(key("a")), None),
        Err(lineage::Error::Cycle)
    );
    assert_eq!(g.query(None).0, 1);
}
#[test]
fn workflow_status_and_path_normalization() {
    let rows = metadata::normalize(
        &json!([{"id":"A","label":" hello   world "},{"id":"a","label":"two"}]),
    );
    assert_eq!(rows[0].label, "hello world");
    assert_eq!(rows[1].id, "a-2");
    assert_eq!(metadata::bounds(Some(1), Some(2.)), (220, 1.));
    assert_eq!(metadata::parent("/a\\b/c").unwrap(), "/a\\b");
}
#[test]
fn partial_disk_scan_and_aborted_refresh() {
    use disk_scan::*;
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let tree = p.join("tree");
    fs::create_dir(&tree).unwrap();
    fs::write(tree.join("a"), "three").unwrap();
    let (tx, rx) = mpsc::channel();
    let repo = Repository {
        name: "repo".into(),
        trees: vec![
            Tree {
                name: "tree".into(),
                path: tree,
                reclaimable: true,
            },
            Tree {
                name: "missing".into(),
                path: p.join("bad"),
                reclaimable: false,
            },
        ],
    };
    let report = start(
        p.into(),
        "scan".into(),
        vec![repo],
        Cancel::default(),
        tx.clone(),
    )
    .join()
    .unwrap()
    .unwrap();
    assert_eq!((report.unavailable, report.total), (1, 5));
    assert!(rx.try_iter().last().unwrap().complete);
    let stop = Cancel::default();
    stop.cancel();
    assert!(matches!(
        start(p.into(), "abort".into(), vec![], stop, tx)
            .join()
            .unwrap(),
        Err(Error::Cancelled)
    ));
    assert_eq!(reopen(p).unwrap().unwrap().total, 5);
    let tiles = compact(
        (0..49)
            .map(|i| Tile {
                name: i.to_string(),
                bytes: 1,
                omitted: 0,
            })
            .collect(),
    );
    assert_eq!(tiles[47].omitted, 2);
    assert_eq!(tiles.iter().map(|t| t.bytes).sum::<u64>(), 49);
}
