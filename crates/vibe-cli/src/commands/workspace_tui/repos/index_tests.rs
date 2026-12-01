use super::super::{LoadResult, data::RepoKind};
use super::*;
use std::path::PathBuf;

fn repo(name: &str, scope: &str) -> RepoEntry {
    RepoEntry {
        name: name.into(),
        kind: RepoKind::Local,
        enabled: true,
        channel_or_source: "https://t.me/+private".into(),
        account: None,
        account_id: None,
        depth: None,
        repo_id: None,
        peer_id: None,
        source_scope: scope.into(),
        registry: None,
        root: PathBuf::new(),
    }
}
fn row(version: &str) -> PackageRow {
    PackageRow {
        group: "org.test".into(),
        name: "needle".into(),
        version: version.into(),
        kind: "module".into(),
        description: "password=private".into(),
        content_sha256: None,
        post_msg_id: None,
        repo: "shared".into(),
    }
}
fn state() -> ReposState {
    let mut s = ReposState::new(PathBuf::new(), None, false);
    s.index.entries = vec![
        IndexedRepo {
            repo: repo("shared", "project"),
            rows: vec![row("1.9.0"), row("1.10.0")],
        },
        IndexedRepo {
            repo: repo("shared", "global"),
            rows: vec![row("2.0.0")],
        },
    ];
    s
}

#[test]
fn unactivated_offline_snapshots_include_both_scopes_and_redact_search_metadata() {
    let s = state();
    assert!(!s.started);
    let rows = s.search_rows();
    assert_eq!(rows.len(), 5);
    assert!(rows.iter().all(|r| !r.subtitle.contains("private")));
    assert!(rows.iter().any(|r| matches!(&r.target,
        Target::Package { repo, scope, coordinate } if repo == "shared"
            && scope == "global" && coordinate == "org.test/needle@2.0.0")));
    let links = s.published_matches("org.test/needle");
    assert_eq!(links.len(), 2);
    assert_eq!(links[0].version, "1.10.0");
    assert_eq!(links[1].scope, "global");
    assert!(s.published_matches("org.test/absent").is_empty());
}

#[test]
fn exact_teleport_pins_card_scope_and_rejects_stale_browser_loads() {
    let mut s = state();
    s.repo_generation = 3;
    s.repo_loading = true;
    s.package_generations.insert("shared".into(), 4);
    s.tx.send(LoadResult::Repos(3, Ok(vec![repo("unrelated", "project")])))
        .unwrap();
    s.tx.send(LoadResult::Packages(
        "shared".into(),
        4,
        Ok(vec![row("9.0.0")]),
    ))
    .unwrap();
    assert!(!s.jump_package("shared", "global", "org.test/needle@1.10.0"));
    assert!(s.jump_package("shared", "global", "org.test/needle@2.0.0"));
    s.poll();
    let card = s.profile.card.as_ref().unwrap();
    assert_eq!(card.target().scope, "global");
    assert_eq!(card.target().repo, "shared");
    assert_eq!(card.package().version, "2.0.0");
    assert_eq!(s.selected_repo().unwrap().source_scope, "global");
    assert_eq!(s.visible_packages()[0].version, "2.0.0");
    assert!(matches!(s.preview.view, super::super::preview::View::Empty));
    assert!(s.jump_package("shared", "project", "org.test/needle@1.10.0"));
    assert_eq!(s.profile.card.as_ref().unwrap().target().scope, "project");
    assert_eq!(s.package_selection, 1);
    assert!(s.jump_repo("shared", "global"));
    assert!(s.profile.card.is_none());
    assert!(!s.jump_repo("shared", "missing"));
}

#[test]
fn index_results_are_generation_checked_and_never_redirect_selection() {
    let mut s = state();
    assert!(s.jump_repo("shared", "global"));
    s.index.generation = 2;
    s.index.tx.send((1, Vec::new())).unwrap();
    assert!(!s.poll_index());
    assert_eq!(s.index.entries.len(), 2);
    s.index
        .tx
        .send((
            2,
            vec![IndexedRepo {
                repo: repo("elsewhere", "global"),
                rows: vec![],
            }],
        ))
        .unwrap();
    assert!(s.poll_index());
    assert_eq!(s.selected_repo().unwrap().name, "shared");
}

#[test]
fn loaded_synthetic_inventory_supports_search_and_exact_jump() {
    let mut s = ReposState::synthetic(
        vec![repo("shared", "global")],
        vec![("shared".into(), vec![row("1.0.0")])],
    );
    s.start_index();
    assert_eq!(s.search_rows().len(), 2);
    assert_eq!(s.published_matches("org.test/needle").len(), 1);
    assert!(s.jump_package("shared", "global", "org.test/needle@1.0.0"));
}

#[test]
fn local_inventory_worker_is_offline_and_does_not_activate_browser() {
    let root = tempfile::tempdir().unwrap();
    let package = root.path().join("vibevm/vibepacks/org.test/needle/v1.0.0");
    std::fs::create_dir_all(&package).unwrap();
    std::fs::write(
        package.join("vibe.toml"),
        "[package]\ngroup = 'org.test'\nname = 'needle'\nversion = '1.0.0'\nkind = 'module'\n",
    )
    .unwrap();
    let mut s = ReposState::new(root.path().to_path_buf(), None, true);
    s.start_index();
    // Receive directly instead of timing-sensitive polling.
    let (generation, entries) = s
        .index
        .rx
        .recv_timeout(std::time::Duration::from_secs(10))
        .unwrap();
    assert_eq!(generation, 0);
    assert!(entries.iter().any(|entry| {
        entry.repo.name == "embedded"
            && entry
                .rows
                .iter()
                .any(|r| r.group == "org.test" && r.name == "needle")
    }));
    assert!(!s.started);
}

#[test]
fn contributor_defaults_use_only_matching_cached_packages() {
    let mut repos = state();
    for (i, entry) in repos.index.entries.iter_mut().enumerate() {
        entry.repo.registry=Some(serde_json::from_value(serde_json::json!({"name":"shared", "type":"localdir", "url":format!("/registries/{i}")})).unwrap());
    }
    assert_eq!(repos.publish_choices(None).len(), 2);
    assert!(repos.publish_choices(Some("org.test/absent")).is_empty());
    assert_eq!(repos.publish_choices(Some("org.test/needle")).len(), 2);
    repos.index.entries.pop();
    assert_eq!(repos.publish_choices(Some("org.test/needle")).len(), 1);
}
