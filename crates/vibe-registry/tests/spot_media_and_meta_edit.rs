//! Presentation names and covers do not participate in artifact identity.
use image::{DynamicImage, ImageFormat};
use std::{fs, io::Cursor, sync::Arc};
use vibe_registry::spot::{
    accounts::*,
    catalog::{SpotCatalogClient, materialize_verified_package},
    manager::create_unencrypted_spot_repo,
    peers::parse_head_pointer,
    publish::*,
    transport::*,
    wire::*,
};

#[test]
fn filenames_are_bounded_leaf_names() {
    for name in ["MyApp-1.0.tar.gz", "Release_2.png"] {
        assert_eq!(validate_spot_filename(&format!(" {name} ")).unwrap(), name);
    }
    for name in [
        "",
        ".",
        "a..b",
        "./nested",
        "a\\b",
        "nul\0",
        "x\n",
        &"字".repeat(129),
    ] {
        assert!(validate_spot_filename(name).is_err());
    }
}
fn picture(fmt: ImageFormat, w: u32, h: u32) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    DynamicImage::new_rgb8(w, h)
        .write_to(&mut buf, fmt)
        .unwrap();
    buf.into_inner()
}
#[test]
fn cover_codecs_and_thumbnail_bounds() {
    for fmt in [
        ImageFormat::Jpeg,
        ImageFormat::Bmp,
        ImageFormat::Tiff,
        ImageFormat::Png,
    ] {
        let original = picture(fmt, 640, 320);
        let png = normalize_cover_to_png(&original).unwrap();
        if fmt == ImageFormat::Png {
            assert_eq!(png, original);
        }
        assert_eq!(validate_custom_png(&png).unwrap(), (640, 320));
        let opts = EncodeOptions {
            repo_id: "repo".into(),
            pub_id: "pub".into(),
            kind: SpotDocumentKind::Package,
            max_chunk_plaintext: 100,
            cover: CoverSpec::CustomPng(png),
        };
        let (parts, _) = encode_document_parts(&opts, SpotProtection::Plain, b"fixture").unwrap();
        assert_eq!(
            decode_document_parts(
                &[&parts[0]],
                SpotProtection::Plain,
                Some("repo"),
                Some("pub"),
                Some(SpotDocumentKind::Package)
            )
            .unwrap()
            .plaintext,
            b"fixture"
        );
        let thumb = make_telegram_thumbnail_jpeg(&original).unwrap();
        assert!(thumb.len() <= 200 * 1024);
        let im = image::load_from_memory_with_format(&thumb, ImageFormat::Jpeg).unwrap();
        assert_eq!((im.width(), im.height()), (320, 160));
    }
    for bad in [
        b"text".to_vec(),
        picture(ImageFormat::Bmp, 2049, 1),
        vec![0; 8 * 1024 * 1024 + 1],
    ] {
        assert!(normalize_cover_to_png(&bad).is_err());
        assert!(make_telegram_thumbnail_jpeg(&bad).is_err());
    }
}
struct Login(&'static str);
impl LoginPrompt for Login {
    fn prompt_phone(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some(self.0.into()))
    }
    fn prompt_code(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some("111".into()))
    }
    fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(None)
    }
}
fn channel(raw: bool) {
    let root = tempfile::tempdir().unwrap();
    let reader = tempfile::tempdir().unwrap();
    let pkg = tempfile::tempdir().unwrap();
    let t = Arc::new(MockTelegramServer::new());
    let writer = AccountManager::for_transport(root.path(), t.as_ref());
    let other = AccountManager::for_transport(reader.path(), t.as_ref());
    for (id, phone) in [("writer", "+501"), ("reader", "+502")] {
        t.add_user(id, phone, id, "111", None).unwrap();
    }
    let acct = writer
        .login_interactive(None, &mut Login("+501"), t.as_ref())
        .unwrap();
    other
        .login_interactive(None, &mut Login("+502"), t.as_ref())
        .unwrap();
    let repo = create_unencrypted_spot_repo(
        &writer,
        &root.path().join("registry.toml"),
        &CreateRepoRequest {
            data_endpoint: None,
            alias: "fixture".into(),
            kind: PeerKind::PublicChannel,
            title: "fixture".into(),
            initial_about: String::new(),
            op_id: None,
            repo_id: None,
            export_access_to: None,
        },
        None,
        false,
        &mut Login("+501"),
        false,
        t.as_ref(),
        raw,
    )
    .unwrap();
    let p = &repo.peer.id;
    t.add_member_with_rights(p, "reader", PeerRights::reader_only())
        .unwrap();
    let preview_cover = root.path().join("preview-cover.png");
    fs::write(&preview_cover, picture(ImageFormat::Png, 64, 32)).unwrap();
    let publish_opts = |version: &str, new_meta, replace, delete_old| {
        fs::write(
            pkg.path().join("vibe.toml"),
            format!(
                "[package]\ngroup='org.demo'\nname='fixture'\nkind='flow'\nversion='{version}'\n"
            ),
        )
        .unwrap();
        publish_package(
            &acct,
            writer.layout(),
            if raw {
                SpotProtection::Raw
            } else {
                SpotProtection::Plain
            },
            &PublishPackageRequest {
                torrent: None,
                filename: Some("Not-the-coordinate".into()),
                new_meta,
                zip: false,
                repo_id: repo.repo_id.clone(),
                peer_id: p.clone(),
                package_dir: pkg.path().into(),
                custom_cover_png: Some(preview_cover.clone()),
                description: None,
                max_chunk_plaintext: 1 << 20,
                op_id: None,
                replace,
                delete_old,
                presentation_only_update: false,
            },
            false,
            t.as_ref(),
        )
    };
    let head = || parse_head_pointer(&t.get_peer_info(&acct.session, p).unwrap().about, p).unwrap();
    let posts = || {
        t.get_history_page(&acct.session, p, None, 100)
            .unwrap()
            .messages
            .into_iter()
            .filter(|m| {
                m.document.as_ref().is_some_and(|d| {
                    d.filename.starts_with("meta-") || d.filename == "vibe-spot-meta.json"
                })
            })
            .inspect(|m| assert_eq!(m.text, "Vibe repository index"))
            .count()
    };
    let install = |r: &PublishOutcome| {
        let c = SpotCatalogClient::open(
            &repo.registry_entry,
            reader.path(),
            t.clone(),
            false,
            Some(p.clone()),
        )
        .unwrap();
        let fetched = c
            .fetch_package_default("org.demo", "fixture", &r.version, None)
            .unwrap();
        assert_eq!(fetched.entry.doc_sha256, r.doc_sha256);
        let dest = reader.path().join(&r.version);
        assert_eq!(
            materialize_verified_package(&fetched, &dest)
                .unwrap()
                .content_sha256,
            r.content_sha256
        );
        assert!(
            fs::read_to_string(dest.join("vibe.toml"))
                .unwrap()
                .contains(&r.version)
        );
    };
    let fault = |kind| {
        t.push_fault(FaultRule {
            user_id: None,
            op: "edit_message_document".into(),
            kind,
        })
        .unwrap()
    };
    let publish = |version: &str, new_meta| publish_opts(version, new_meta, false, false);
    let genesis = head();
    let first = publish("1.0.0", false).unwrap();
    let before = head();
    let second = publish("1.0.1", false).unwrap();
    assert!(first.meta_reused && second.meta_reused);
    assert_eq!(second.meta_msg_id, genesis.msg_id);
    assert_eq!(before.msg_id, head().msg_id);
    assert_ne!(before.doc_sha256_prefix, head().doc_sha256_prefix);
    assert_eq!(second.meta_generation, first.meta_generation + 1);
    assert_eq!(posts(), 1);
    install(&second);
    fault(FaultKind::EditRefused);
    let fallback = publish("1.0.2", false).unwrap();
    assert!(!fallback.meta_reused);
    assert_ne!(fallback.meta_msg_id, second.meta_msg_id);
    assert_eq!(posts(), 2);
    install(&fallback);
    let fresh = publish("1.0.3", true).unwrap();
    assert!(!fresh.meta_reused);
    assert_ne!(fresh.meta_msg_id, fallback.meta_msg_id);
    assert_eq!(posts(), 3);
    install(&fresh);
    let cached = SpotCatalogClient::open(
        &repo.registry_entry,
        reader.path(),
        t.clone(),
        false,
        Some(p.clone()),
    )
    .unwrap();
    t.clear_calls().unwrap();
    for _ in 0..5 {
        assert_eq!(
            cached.list_versions("org.demo", "fixture").unwrap().len(),
            4
        );
        assert_eq!(cached.search("fixture").unwrap().len(), 4);
        assert_eq!(
            cached.resolve_head(None).unwrap().snapshot.generation,
            fresh.meta_generation
        );
    }
    let calls = t.recorded_calls().unwrap();
    let entry = cached
        .resolve_head(None)
        .unwrap()
        .snapshot
        .entries
        .into_iter()
        .find(|entry| entry.version == fresh.version)
        .unwrap();
    t.clear_calls().unwrap();
    let preview = cached
        .load_package_cover_preview(&entry, true, 64, 64)
        .unwrap()
        .unwrap();
    assert_eq!((preview.width, preview.height), (64, 32));
    assert_eq!(preview.format, if raw { "JPEG" } else { "PNG" });
    let preview_calls = t.recorded_calls().unwrap();
    if raw {
        assert!(
            !preview_calls
                .iter()
                .any(|call| call.op == "download_document")
        );
    }
    t.clear_calls().unwrap();
    assert_eq!(
        cached
            .load_package_cover_preview(&entry, true, 64, 64)
            .unwrap()
            .unwrap(),
        preview
    );
    assert!(t.recorded_calls().unwrap().is_empty());
    let mut changed_entry = entry.clone();
    changed_entry.part_locators[0].push('0');
    assert!(
        vibe_registry::spot::catalog::cached_package_cover_preview(
            &cached.storage,
            &cached.account.account_id,
            p,
            &changed_entry,
            64,
            64
        )
        .unwrap()
        .is_none()
    );
    for op in ["get_peer_info", "get_message_by_id"] {
        assert_eq!(calls.iter().filter(|c| c.op == op).count(), 1, "{op}");
    }
    std::fs::write(pkg.path().join("README.md"), "replacement content").unwrap();
    let err = publish("1.0.0", false).unwrap_err();
    assert!(err.to_string().contains("--replace"));
    let replacement = publish_opts("1.0.0", false, true, true).unwrap();
    assert!(replacement.replaced_existing);
    assert_eq!(replacement.deleted_old_msg_ids, first.part_msg_ids);
    assert_eq!(replacement.old_delete_error, None);
    assert_eq!(replacement.meta_generation, fresh.meta_generation + 1);
    for id in first.part_msg_ids {
        assert!(t.get_message_by_id(&acct.session, p, id).unwrap().is_none());
    }
    assert_eq!(
        cached.resolve_head(None).unwrap().snapshot.generation,
        fresh.meta_generation
    );
    assert_eq!(
        cached.resolve_head_fresh(None).unwrap().snapshot.generation,
        replacement.meta_generation
    );
    assert_eq!(
        cached
            .fetch_package_default("org.demo", "fixture", "1.0.0", None)
            .unwrap()
            .content_sha256,
        replacement.content_sha256
    );
    // A forged stale plan must never turn a live post into deletion authority.
    let gc_client = SpotCatalogClient::open(
        &repo.registry_entry,
        root.path(),
        t.clone(),
        false,
        Some(p.clone()),
    )
    .unwrap();
    let mut gc_plan =
        vibe_registry::spot::manager::plan_channel_gc(&gc_client, t.as_ref()).unwrap();
    assert!(!gc_plan.orphans.is_empty());
    gc_plan.orphans[0].msg_id = replacement.part_msg_ids[0];
    t.clear_calls().unwrap();
    assert!(
        vibe_registry::spot::manager::execute_channel_gc(&gc_client, &gc_plan, t.as_ref()).is_err()
    );
    assert!(
        !t.recorded_calls()
            .unwrap()
            .iter()
            .any(|call| call.op == "delete_messages")
    );
    let old = head();
    fault(FaultKind::TimeoutAfterWrite);
    let err = publish("1.0.4", false).unwrap_err();
    assert!(
        err.to_string().contains("vibe registry spot recover"),
        "{err}"
    );
    assert_eq!(head(), old);
    assert_eq!(posts(), 3);
    let owner = SpotCatalogClient::open(
        &repo.registry_entry,
        root.path(),
        t.clone(),
        false,
        Some(p.clone()),
    )
    .unwrap();
    assert_eq!(
        vibe_registry::spot::manager::recover_head_pointer(&owner, t.as_ref()).unwrap(),
        replacement.meta_generation + 1
    );
    assert_eq!(head().msg_id, old.msg_id);
    assert_ne!(head().doc_sha256_prefix, old.doc_sha256_prefix);
    t.push_fault(FaultRule {
        user_id: None,
        op: "edit_peer_about".into(),
        kind: FaultKind::Disconnected,
    })
    .unwrap();
    let err = publish("1.0.5", false).unwrap_err();
    assert!(
        err.to_string().contains("vibe registry spot recover"),
        "{err}"
    );
    assert_eq!(posts(), 3);
}
#[test]
fn plain_channel_reuse_refusal_and_ambiguous_edit() {
    channel(false)
}
#[test]
fn raw_basic_group_scans_past_matching_names_and_captions() {
    use vibe_registry::spot::peers::{SpotHeadPointer, resolve_head};
    let home = tempfile::tempdir().unwrap();
    let t = MockTelegramServer::new();
    t.add_user("writer", "+501", "Writer", "111", None).unwrap();
    let acct = AccountManager::for_transport(home.path(), &t)
        .login_interactive(None, &mut Login("+501"), &t)
        .unwrap();
    let p = PeerId("group".into());
    t.seed_peer(
        p.clone(),
        PeerKind::BasicGroup,
        "Fixture",
        "",
        None,
        "writer",
        true,
    )
    .unwrap();
    let info = t.get_peer_info(&acct.session, &p).unwrap();
    let send = |b: &[u8]| {
        t.send_document(
            &acct.session,
            &p,
            "vibe-spot-meta.json",
            "application/json",
            b,
            "Vibe repository index",
        )
        .unwrap()
        .local_msg_id
    };
    let (bytes, sha) = encode_raw_meta(&SpotMetaSnapshot::empty("fixture")).unwrap();
    let id = send(&bytes);
    let ptr = SpotHeadPointer::for_peer(&info, "publication", &sha, 1, Some(id));
    assert!(ptr.msg_id.is_none());
    t.edit_peer_about(&acct.session, &p, &ptr.format_marker())
        .unwrap();
    let mut another = bytes.clone();
    another.push(b' ');
    send(&another);
    send(b"not a snapshot");
    let found = resolve_head(
        &acct,
        &p,
        "fixture",
        SpotProtection::Raw,
        None,
        None,
        false,
        &t,
    )
    .unwrap();
    assert_eq!(found.part_msg_ids, [id]);
    assert_eq!(found.doc_sha256, sha);
}
#[test]
fn raw_channel_reuse_refusal_and_ambiguous_edit() {
    channel(true)
}
