//! End-to-end runs of `mirror_with`, `write_dry_run` and the GitHub source
//! against the loopback fakes.

use super::fake::*;
use super::*;

#[test]
fn fresh_mirror_creates_the_release_uploads_everything_and_reruns_as_a_no_op() {
    let (server, state) = gitverse_fake();
    let source = fixture();
    let (report, _) = mirror(&server, &source, false).unwrap();
    assert!(report.created);
    assert_eq!(report.uploaded.len(), source.assets.len());
    let requests = server.requests();
    let names = uploads(&requests);
    assert_eq!(
        names,
        source
            .assets
            .iter()
            .map(|a| a.name.clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(names.last().unwrap(), super::super::source::COMPANION_NAME);
    for request in &requests {
        assert_eq!(request.accept.as_deref(), Some(GITVERSE_ACCEPT));
        assert_eq!(
            request.authorization.as_deref(),
            Some(&*format!("Bearer {TOKEN}"))
        );
    }
    {
        let state = state.lock().unwrap();
        assert_eq!(state.releases.len(), 1);
        assert!(!state.releases[0].draft);
        for asset in &source.assets {
            let stored = state.releases[0]
                .assets
                .iter()
                .find(|a| a.1 == asset.name)
                .unwrap();
            assert_eq!(stored.2, asset.bytes, "{} stored byte-for-byte", asset.name);
        }
    }

    server.clear();
    let (again, _) = mirror(&server, &source, false).unwrap();
    assert!(!again.created);
    assert_eq!(again.release_id, report.release_id);
    assert_eq!(again.skipped.len(), source.assets.len());
    assert!(again.uploaded.is_empty() && again.replaced.is_empty());
    assert!(
        server.requests().iter().all(|r| r.method == "GET"),
        "a rerun only reads"
    );
}

/// Opaque, already-final attachments: this exercises mirror planning only,
/// not the production packer or ZIP validity.
fn six_asset_mirror_fixture() -> SourceRelease {
    let mut source = fixture();
    source.assets.retain(|asset| {
        asset.name.ends_with(".zip") && asset.name != super::super::source::COMPANION_NAME
    });
    assert_eq!(source.assets.len(), 5);
    for (index, asset) in source.assets.iter_mut().enumerate() {
        asset.bytes = vec![b'P', index as u8, 0, 255];
        asset.digest = sha256_digest(&asset.bytes);
    }
    let bytes = b"opaque ready companion\0\xff".to_vec();
    source.assets.push(SourceAsset {
        name: "vibevm-release-companion.zip".to_owned(),
        content_type: "application/zip",
        digest: sha256_digest(&bytes),
        bytes,
    });
    source
}

#[test]
fn six_asset_mirror_repeat_is_read_only_and_companion_hash_refusal_is_atomic() {
    let (server, state) = gitverse_fake();
    let source = six_asset_mirror_fixture();
    let (first, _) = mirror(&server, &source, false).unwrap();
    assert_eq!(first.uploaded.len(), 6);
    let before = {
        let state = state.lock().unwrap();
        (state.next_id, state.releases[0].assets.clone())
    };

    server.clear();
    let (repeat, _) = mirror(&server, &source, false).unwrap();
    assert!(!repeat.created);
    assert_eq!(repeat.release_id, first.release_id);
    assert_eq!(repeat.skipped.len(), 6);
    assert!(repeat.uploaded.is_empty() && repeat.replaced.is_empty());
    let requests = server.requests();
    assert!(!requests.is_empty());
    assert!(requests.iter().all(|request| request.method == "GET"));
    {
        let state = state.lock().unwrap();
        assert_eq!((state.next_id, state.releases[0].assets.clone()), before);
    }

    let mut changed = source.clone();
    let companion = changed.assets.last_mut().unwrap();
    companion.bytes[0] ^= 1; // Same size: refusal must compare hashes.
    companion.digest = sha256_digest(&companion.bytes);
    assert_eq!(
        companion.bytes.len(),
        source.assets.last().unwrap().bytes.len()
    );
    assert_ne!(companion.digest, source.assets.last().unwrap().digest);
    server.clear();
    let error = mirror(&server, &changed, false).unwrap_err().to_string();
    assert!(error.contains("vibevm-release-companion.zip"), "{error}");
    assert!(error.contains("nothing was uploaded"), "{error}");
    assert!(error.contains("--replace"), "{error}");
    let requests = server.requests();
    assert!(!requests.is_empty());
    assert!(requests.iter().all(|request| request.method == "GET"));
    let state = state.lock().unwrap();
    assert_eq!(state.releases.len(), 1);
    assert_eq!((state.next_id, state.releases[0].assets.clone()), before);
}

#[test]
fn six_asset_mirror_refuses_a_legacy_standalone_manifest_before_mutation() {
    let (server, state) = gitverse_fake();
    let source = six_asset_mirror_fixture();
    let legacy = b"INVALID OLD MANIFEST".to_vec();
    {
        let mut state = state.lock().unwrap();
        state.releases.push(GvRelease {
            id: 1,
            tag: source.tag.clone(),
            draft: false,
            assets: vec![(
                2,
                DISTRIBUTION_AGGREGATE_MANIFEST_FILENAME.to_owned(),
                legacy.clone(),
            )],
        });
    }
    let before = {
        let state = state.lock().unwrap();
        (state.next_id, state.releases[0].assets.clone())
    };
    for replace in [false, true] {
        server.clear();
        let error = mirror(&server, &source, replace).unwrap_err().to_string();
        assert!(error.contains(&source.tag), "{error}");
        assert!(
            error.contains(DISTRIBUTION_AGGREGATE_MANIFEST_FILENAME),
            "{error}"
        );
        assert!(error.contains("vibevm-release-companion.zip"), "{error}");
        assert!(error.contains("conflicts with this tag"), "{error}");
        assert!(error.contains("Nothing was uploaded or deleted"), "{error}");
        assert!(error.contains("`--replace` does not remove"), "{error}");
        let requests = server.requests();
        assert!(!requests.is_empty());
        assert!(requests.iter().all(|request| request.method == "GET"));
        let state = state.lock().unwrap();
        assert_eq!(state.releases.len(), 1);
        assert_eq!(state.releases[0].id, 1);
        assert_eq!(state.releases[0].tag, source.tag);
        assert!(!state.releases[0].draft);
        assert_eq!((state.next_id, state.releases[0].assets.clone()), before);
    }
}

#[test]
fn a_draft_hidden_from_the_tag_route_is_found_in_the_list_and_reused() {
    let (server, state) = gitverse_fake();
    {
        let mut state = state.lock().unwrap();
        state.by_tag_hides_drafts = true;
        for index in 0..RELEASES_PER_PAGE {
            state.releases.push(GvRelease {
                id: u64::from(index) + 1,
                tag: format!("v0.0.{index}"),
                ..GvRelease::default()
            });
        }
        state.releases.push(GvRelease {
            id: 77,
            tag: "v1.0.0".to_string(),
            draft: true,
            assets: Vec::new(),
        });
    }
    let (report, out) = mirror(&server, &fixture(), false).unwrap();
    assert!(!report.created);
    assert_eq!(report.release_id, 77);
    assert!(out.contains("is a draft"));
    let pages = server
        .requests()
        .iter()
        .filter(|r| r.method == "GET" && r.path == format!("{REPO}/releases"))
        .count();
    assert_eq!(pages, 2, "the second list page holds the draft");
}

#[test]
fn a_differing_asset_is_refused_without_replace_and_replaced_with_it() {
    let (server, state) = gitverse_fake();
    let source = fixture();
    mirror(&server, &source, false).unwrap();
    let changed = source.assets[1].name.clone();
    {
        let mut state = state.lock().unwrap();
        let asset = state.releases[0]
            .assets
            .iter_mut()
            .find(|a| a.1 == changed)
            .unwrap();
        // Same size, other bytes: only the digest comparison can tell.
        asset.2[0] ^= 0xff;
    }
    server.clear();
    let error = mirror(&server, &source, false).unwrap_err().to_string();
    assert!(
        error.contains(&changed) && error.contains("--replace"),
        "{error}"
    );
    assert!(
        server.requests().iter().all(|r| r.method == "GET"),
        "a refused run writes nothing"
    );

    server.clear();
    let (report, _) = mirror(&server, &source, true).unwrap();
    assert_eq!(report.replaced, vec![changed.clone()]);
    assert_eq!(report.skipped.len(), source.assets.len() - 1);
    assert_eq!(uploads(&server.requests()), vec![changed.clone()]);
    let state = state.lock().unwrap();
    let stored = state.releases[0]
        .assets
        .iter()
        .find(|a| a.1 == changed)
        .unwrap();
    assert_eq!(stored.2, source.assets[1].bytes);
}

#[test]
fn replacing_deletes_the_manifest_before_any_other_asset() {
    let (server, state) = gitverse_fake();
    let source = fixture();
    mirror(&server, &source, false).unwrap();
    let old_manifest_id = {
        let mut state = state.lock().unwrap();
        for asset in state.releases[0].assets.iter_mut() {
            if asset.1 == super::super::source::COMPANION_NAME || asset.1 == source.assets[0].name {
                asset.2.push(b'!');
            }
        }
        state.releases[0]
            .assets
            .iter()
            .find(|a| a.1 == super::super::source::COMPANION_NAME)
            .unwrap()
            .0
    };
    server.clear();
    mirror(&server, &source, true).unwrap();
    let requests = server.requests();
    let deletes = requests
        .iter()
        .filter(|r| r.method == "DELETE")
        .collect::<Vec<_>>();
    assert_eq!(deletes.len(), 2);
    let names = uploads(&requests);
    assert_eq!(names.first().unwrap(), &source.assets[0].name);
    assert_eq!(names.last().unwrap(), super::super::source::COMPANION_NAME);
    assert!(
        deletes[0]
            .path
            .ends_with(&format!("/assets/{old_manifest_id}")),
        "the old manifest goes first"
    );
}

#[test]
fn duplicate_remote_names_stop_the_run() {
    let (server, state) = gitverse_fake();
    let source = fixture();
    mirror(&server, &source, false).unwrap();
    {
        let mut state = state.lock().unwrap();
        let copy = state.releases[0].assets[0].clone();
        state.releases[0].assets.push((999, copy.1, copy.2));
    }
    let error = mirror(&server, &source, true).unwrap_err().to_string();
    assert!(error.contains("more than once"), "{error}");
}

#[test]
fn server_errors_never_echo_the_token() {
    let server = FakeServer::start(Arc::new(|request, _| {
        (
            500,
            request
                .authorization
                .clone()
                .unwrap_or_default()
                .into_bytes(),
        )
    }));
    let error = client_for(&server)
        .find_release("v1.0.0")
        .unwrap_err()
        .to_string();
    assert!(error.contains("500"), "{error}");
    assert!(!error.contains(TOKEN), "{error}");
    assert!(error.contains("Bearer ***"), "{error}");
}

#[test]
fn dry_run_lists_every_request_without_a_token_or_a_connection() {
    let (server, _) = gitverse_fake();
    let source = fixture();
    let endpoint = Endpoint::new(&server.base, "vibevm", "vibevm").unwrap();
    let mut out = Vec::new();
    write_dry_run(&mut out, &endpoint, &source, false).unwrap();
    let out = String::from_utf8(out).unwrap();
    assert!(server.requests().is_empty(), "dry run sends nothing");
    assert!(!out.contains(TOKEN));
    assert!(out.contains(GITVERSE_ACCEPT));
    assert!(out.contains(&format!(
        "GET    {}{REPO}/releases/tags/v1.0.0",
        server.base
    )));
    assert!(out.contains("\"is_authorized_only\":false"));
    for asset in &source.assets {
        assert!(
            out.contains(&format!(
                "POST   {}{REPO}/releases/{{release_id}}/assets?name={} multipart attachment=@{}",
                server.base, asset.name, asset.name
            )),
            "{out}"
        );
    }
    assert!(out.contains("stops the run before any upload"));
    assert!(!out.contains("has no file extension"));
    let mut with_replace = Vec::new();
    write_dry_run(&mut with_replace, &endpoint, &source, true).unwrap();
    assert!(
        String::from_utf8(with_replace)
            .unwrap()
            .contains("/releases/{release_id}/assets/{asset_id}")
    );
}

#[test]
fn source_mirrors_the_published_github_release() {
    assert_eq!(published_source(None), fixture());
}

#[test]
fn gitverse_notes_come_from_the_github_release_body() {
    assert_eq!(
        published_source(Some("- Changed X.")).notes,
        Some("- Changed X.".to_owned())
    );
    assert_eq!(published_source(Some(" \n\t")).notes, None);
}

fn published_source(body: Option<&'static str>) -> SourceRelease {
    let files = Arc::new(fixture_files());
    let names = files.keys().cloned().collect::<Vec<_>>();
    let handler_files = files.clone();
    let server = FakeServer::start(Arc::new(move |request, _| {
        assert!(
            request.authorization.is_none(),
            "GitHub reads are anonymous"
        );
        let path = request.path.as_str();
        if path == "/repos/vibevm/vibevm/releases/tags/v1.0.0" {
            let mut release = serde_json::json!({"id": 5, "tag_name": "v1.0.0", "draft": false});
            if let Some(notes) = body {
                release["body"] = notes.into();
            }
            return (200, json(release));
        }
        if path == "/repos/vibevm/vibevm/releases/5/assets" {
            let items = names
                .iter()
                .enumerate()
                .map(|(index, name)| {
                    let bytes = &handler_files[name];
                    serde_json::json!({
                        "id": index + 1, "name": name, "size": bytes.len(),
                        "digest": sha256_digest(bytes),
                    })
                })
                .collect::<Vec<_>>();
            return (200, json(serde_json::Value::Array(items)));
        }
        if let Some(id) = path.strip_prefix("/repos/vibevm/vibevm/releases/assets/") {
            let index: usize = id.parse().unwrap();
            return (200, handler_files[&names[index - 1]].clone());
        }
        not_found()
    }));
    let github = GithubReleaseClient::anonymous_with_endpoints(
        "vibevm",
        "vibevm",
        &server.base,
        &server.base,
    )
    .unwrap();
    from_github(&github, &version()).unwrap()
}

#[test]
fn a_release_list_answering_not_found_on_an_empty_repository_still_creates_the_release() {
    let (server, state) = gitverse_fake();
    state.lock().unwrap().empty_list_is_not_found = true;
    let source = fixture();
    let (report, _) = mirror(&server, &source, false).unwrap();
    assert!(report.created);
    assert_eq!(report.uploaded.len(), source.assets.len());
    assert_eq!(state.lock().unwrap().releases.len(), 1);
}
