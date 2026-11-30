//! Integration tests for `SPOT14-PEERS` / S10 (`PROP-078#SPOT-HEAD`, `PROP-079#WIRE-INDEX`).
//!
//! Covers ALL FOUR supported peer kinds (`PublicChannel`, `PrivateChannel`, `Supergroup`,
//! and `BasicGroup` with genuinely distinct per-account `local_msg_id`s), multipart META
//! bootstrap, broken/deleted/foreign pointer refusal, stale cache fallback, rollback
//! detection, and preservation of unrelated `about` text.

use tempfile::TempDir;
use vibe_registry::spot::accounts::{AccountManager, LoginPrompt, SpotAccountError};
use vibe_registry::spot::peers::{
    HeadResolution, SpotHeadPointer, SpotPeerError, fetch_publication_parts, parse_head_pointer,
    resolve_head, resolve_head_with_stale_fallback, splice_head_pointer, strip_head_pointer,
};
use vibe_registry::spot::transport::{
    MockTelegramServer, PeerId, PeerKind, PeerRights, TelegramTransport,
};
use vibe_registry::spot::wire::{
    CoverSpec, EncodeOptions, SpotDocumentKind, SpotEntryKind, SpotKey, SpotMetaEntry,
    SpotMetaSnapshot, decode_document_parts, encode_document_parts,
};

struct FixedLogin(&'static str, &'static str);
impl LoginPrompt for FixedLogin {
    fn prompt_phone(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some(self.0.into()))
    }
    fn prompt_code(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some(self.1.into()))
    }
    fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(None)
    }
}

fn publish_sample_repo(
    server: &MockTelegramServer,
    writer_session: &vibe_registry::spot::transport::SessionToken,
    peer_id: &PeerId,
    repo_id: &str,
    key: &SpotKey,
    multipart_meta: bool,
    existing_about_prefix: &str,
) -> (SpotMetaSnapshot, String, Vec<u64>, Vec<u64>) {
    let peer = server.get_peer_info(writer_session, peer_id).unwrap();
    // Publish a 2-part package payload first.
    let pkg_payload = vec![0x42u8; 4096];
    let (pkg_parts, pkg_doc_sha) = encode_document_parts(
        &EncodeOptions {
            repo_id: repo_id.into(),
            pub_id: "pkg-hello-100".into(),
            kind: SpotDocumentKind::Package,
            max_chunk_plaintext: 2048,
            cover: CoverSpec::Package {
                name: "org.demo/hello".into(),
                version: "1.0.0".into(),
            },
        },
        key,
        &pkg_payload,
    )
    .unwrap();
    assert_eq!(pkg_parts.len(), 2);
    let mut pkg_msg_ids = Vec::new();
    let mut part_locators = Vec::new();
    for (idx, png) in pkg_parts.iter().enumerate() {
        let mref = server
            .send_document(
                writer_session,
                peer_id,
                &format!("hello-part-{idx}.png"),
                "image/png",
                png,
                "spot:package",
            )
            .unwrap();
        pkg_msg_ids.push(mref.local_msg_id);
        if peer.kind.uses_per_account_message_ids() {
            part_locators.push(format!("pub:pkg-hello-100:part:{idx}"));
        } else {
            part_locators.push(format!("msg:{}", mref.local_msg_id));
        }
    }

    let mut snap = SpotMetaSnapshot::empty(repo_id);
    snap.generation = 1;
    snap.predecessor_doc_sha256 = Some("0".repeat(64));
    snap.entries.push(SpotMetaEntry {
        group: "org.demo".into(),
        name: "hello".into(),
        version: "1.0.0".into(),
        pub_id: "pkg-hello-100".into(),
        kind: SpotEntryKind::Package,
        content_sha256: "a".repeat(64),
        doc_sha256: pkg_doc_sha,
        part_count: 2,
        part_locators,
        description: Some("hello pkg".into()),
    });
    let meta_bytes = snap.to_json_bytes().unwrap();
    let max_meta_part = if multipart_meta {
        (meta_bytes.len() / 2).max(32)
    } else {
        1024 * 1024
    };
    let (meta_parts, meta_doc_sha) = encode_document_parts(
        &EncodeOptions {
            repo_id: repo_id.into(),
            pub_id: "meta-gen-1".into(),
            kind: SpotDocumentKind::Meta,
            max_chunk_plaintext: max_meta_part,
            cover: CoverSpec::Meta,
        },
        key,
        &meta_bytes,
    )
    .unwrap();
    if multipart_meta {
        assert!(meta_parts.len() >= 2);
    }

    let mut meta_msg_ids = Vec::new();
    for (idx, png) in meta_parts.iter().enumerate() {
        let mref = server
            .send_document(
                writer_session,
                peer_id,
                &format!("meta-part-{idx}.png"),
                "image/png",
                png,
                "spot:meta",
            )
            .unwrap();
        meta_msg_ids.push(mref.local_msg_id);
    }

    let pointer = SpotHeadPointer::for_peer(
        &peer,
        "meta-gen-1",
        &meta_doc_sha,
        meta_parts.len() as u16,
        meta_msg_ids.first().copied(),
    );
    let updated_about =
        splice_head_pointer(existing_about_prefix, &pointer, peer.about_limit).unwrap();
    server
        .edit_peer_about(writer_session, peer_id, &updated_about)
        .unwrap();
    (snap, meta_doc_sha, meta_msg_ids, pkg_msg_ids)
}

#[test]
fn spot_head_two_readers() {
    let dir_a = TempDir::new().unwrap();
    let dir_b = TempDir::new().unwrap();
    let server = MockTelegramServer::new();
    server
        .add_user("u_alice", "+201", "Alice", "111", None)
        .unwrap();
    server
        .add_user("u_bob", "+202", "Bob", "222", None)
        .unwrap();
    server
        .add_user("u_late", "+203", "LateJoiner", "333", None)
        .unwrap();

    let mgr_a = AccountManager::from_settings_dir(dir_a.path()).with_keyring(std::sync::Arc::new(
        vibe_registry::spot::accounts::FileMockOsKeyring::new(
            dir_a.path().join("test-keyring.json"),
        ),
    ));
    let mgr_b = AccountManager::from_settings_dir(dir_b.path()).with_keyring(std::sync::Arc::new(
        vibe_registry::spot::accounts::FileMockOsKeyring::new(
            dir_b.path().join("test-keyring.json"),
        ),
    ));
    let alice = mgr_a
        .login_interactive(None, &mut FixedLogin("+201", "111"), &server)
        .unwrap();
    let bob = mgr_b
        .login_interactive(None, &mut FixedLogin("+202", "222"), &server)
        .unwrap();
    let key = SpotKey::from_bytes([0x33u8; 32]);

    // Test ALL FOUR supported peer kinds separately!
    let cases = [
        ("peer_pub_ch", PeerKind::PublicChannel, false),
        ("peer_priv_ch", PeerKind::PrivateChannel, false),
        ("peer_sgrp", PeerKind::Supergroup, true), // multipart META!
        ("peer_bgrp", PeerKind::BasicGroup, true), // distinct per-account msg_ids + multipart!
    ];

    for (pid, kind, multipart_meta) in cases {
        let peer_id = PeerId(pid.into());
        let repo_id = format!("repo-{pid}");
        let about_note = "Team notes stay untouched.";
        let username = matches!(kind, PeerKind::PublicChannel).then(|| format!("{pid}_user"));
        server
            .seed_peer(
                peer_id.clone(),
                kind,
                format!("Title {pid}"),
                about_note,
                username,
                "u_alice",
                true,
            )
            .unwrap();
        // Add Bob as reader (no admin rights!).
        server
            .add_member_with_rights(&peer_id, "u_bob", PeerRights::reader_only())
            .unwrap();
        // In BasicGroup, send an extra unrelated chatter message before Alice publishes so
        // Alice and Bob's local message counters diverge even further.
        if kind == PeerKind::BasicGroup {
            server
                .send_text(&alice.session, &peer_id, "welcome chatter")
                .unwrap();
        }

        let (expected_snap, expected_doc_sha, alice_meta_mids, alice_pkg_mids) =
            publish_sample_repo(
                &server,
                &alice.session,
                &peer_id,
                &repo_id,
                &key,
                multipart_meta,
                about_note,
            );

        // Both Alice and Bob independently resolve the exact same verified head!
        let head_a = resolve_head(
            &alice,
            &peer_id,
            &repo_id,
            &key,
            Some(mgr_a.layout()),
            None,
            false,
            &server,
        )
        .unwrap();
        let head_b = resolve_head(
            &bob,
            &peer_id,
            &repo_id,
            &key,
            Some(mgr_b.layout()),
            None,
            false,
            &server,
        )
        .unwrap();

        assert_eq!(head_a.snapshot, expected_snap);
        assert_eq!(head_b.snapshot, expected_snap);
        assert_eq!(head_a.doc_sha256, expected_doc_sha);
        assert_eq!(head_b.doc_sha256, expected_doc_sha);
        assert!(head_b.peer.about.contains(about_note));

        if kind == PeerKind::BasicGroup {
            // Confirm BasicGroup truly used different per-account local_msg_ids!
            assert_ne!(
                head_a.part_msg_ids, head_b.part_msg_ids,
                "basic group must assign distinct per-account message IDs"
            );
            assert!(
                head_a.pointer.msg_id.is_none(),
                "basic group head pointer must not embed a non-portable local msg_id"
            );
        } else {
            assert_eq!(head_a.part_msg_ids, alice_meta_mids);
        }

        // Both readers can fetch and authenticate the 2-part package referenced by META!
        let entry = &head_b.snapshot.entries[0];
        let (bob_pkg_pngs, bob_pkg_mids) = fetch_publication_parts(
            &bob,
            &head_b.peer,
            &repo_id,
            &entry.pub_id,
            entry.part_count,
            &entry.part_locators,
            &server,
        )
        .unwrap();
        if kind == PeerKind::BasicGroup {
            assert_ne!(bob_pkg_mids, alice_pkg_mids);
        }
        let pkg_slices: Vec<&[u8]> = bob_pkg_pngs.iter().map(Vec::as_slice).collect();
        let decoded_pkg = decode_document_parts(
            &pkg_slices,
            &key,
            Some(&repo_id),
            Some(&entry.pub_id),
            Some(SpotDocumentKind::Package),
        )
        .unwrap();
        assert_eq!(decoded_pkg.plaintext, vec![0x42u8; 4096]);
        assert_eq!(decoded_pkg.doc_sha256, entry.doc_sha256);
    }

    // Verify rollback protection, offline cache hit/miss, broken/foreign/deleted pointers,
    // stale cache fallback, and about-limit enforcement on `peer_pub_ch`.
    let pub_peer = PeerId("peer_pub_ch".into());
    let repo_id = "repo-peer_pub_ch";

    // Rollback detection.
    assert!(matches!(
        resolve_head(
            &bob,
            &pub_peer,
            repo_id,
            &key,
            None,
            Some(2),
            false,
            &server
        ),
        Err(SpotPeerError::HeadRollbackDetected {
            known_generation: 2,
            observed_generation: 1
        })
    ));

    // Offline cache hit makes ZERO transport calls.
    let calls_before = server.recorded_calls().unwrap().len();
    let offline_head = resolve_head(
        &bob,
        &pub_peer,
        repo_id,
        &key,
        Some(mgr_b.layout()),
        None,
        true,
        &server,
    )
    .unwrap();
    assert_eq!(offline_head.snapshot.generation, 1);
    assert_eq!(server.recorded_calls().unwrap().len(), calls_before);

    // Offline cache miss fails cleanly.
    assert!(matches!(
        resolve_head(
            &bob,
            &PeerId("peer_uncached".into()),
            "repo-x",
            &key,
            Some(mgr_b.layout()),
            None,
            true,
            &server,
        ),
        Err(SpotPeerError::OfflineCacheMiss)
    ));

    // Pointer parsing rejects missing, malformed, ambiguous, and foreign-peer pointers.
    assert!(matches!(
        parse_head_pointer("no pointer here", &pub_peer),
        Err(SpotPeerError::HeadPointerMissing)
    ));
    assert!(matches!(
        parse_head_pointer("[vibe-spot:v1 broken", &pub_peer),
        Err(SpotPeerError::HeadPointerMalformed)
    ));
    let foreign = "[vibe-spot:v1 peer=other_peer pub=m1 sha=0123456789abcdef parts=1 msg=1]";
    assert!(matches!(
        parse_head_pointer(foreign, &pub_peer),
        Err(SpotPeerError::HeadPointerForeignPeer)
    ));
    let doubled = "[vibe-spot:v1 peer=peer_pub_ch pub=m1 sha=0123456789abcdef parts=1 msg=1] \
         [vibe-spot:v1 peer=peer_pub_ch pub=m2 sha=fedcba9876543210 parts=1 msg=2]";
    assert!(matches!(
        parse_head_pointer(doubled, &pub_peer),
        Err(SpotPeerError::HeadPointerAmbiguous)
    ));

    // About limit overflow refuses without overwriting.
    let p_sample = SpotHeadPointer {
        peer_id: "peer_pub_ch".into(),
        pub_id: "meta-gen-2".into(),
        doc_sha256_prefix: "0123456789abcdef".into(),
        part_count: 1,
        msg_id: Some(9),
    };
    let long_about = "x".repeat(240);
    assert!(matches!(
        splice_head_pointer(&long_about, &p_sample, 255),
        Err(SpotPeerError::AboutLimitExceeded { limit: 255, .. })
    ));

    // Stripping pointer leaves unrelated text intact; missing live pointer yields StaleCache
    // (never an empty catalog, and never guesses another post!).
    let current_about = server
        .get_peer_info(&alice.session, &pub_peer)
        .unwrap()
        .about;
    let stripped = strip_head_pointer(&current_about).unwrap();
    assert_eq!(stripped, "Team notes stay untouched.");
    server
        .edit_peer_about(&alice.session, &pub_peer, &stripped)
        .unwrap();
    assert!(matches!(
        resolve_head(&bob, &pub_peer, repo_id, &key, None, None, false, &server),
        Err(SpotPeerError::HeadPointerMissing)
    ));
    let stale_res = resolve_head_with_stale_fallback(
        &bob,
        &pub_peer,
        repo_id,
        &key,
        Some(mgr_b.layout()),
        None,
        false,
        &server,
    )
    .unwrap();
    assert!(matches!(
        stale_res,
        HeadResolution::StaleCache { ref head, .. } if head.stale && head.snapshot.generation == 1
    ));

    // Basic group with `prior_history_visible = false`: newly joined user cannot read prior META.
    let no_hist_peer = PeerId("peer_nohist".into());
    let no_hist_invite = server
        .seed_peer(
            no_hist_peer.clone(),
            PeerKind::BasicGroup,
            "No History Group",
            "",
            None,
            "u_alice",
            false,
        )
        .unwrap();
    publish_sample_repo(
        &server,
        &alice.session,
        &no_hist_peer,
        "repo-nohist",
        &key,
        false,
        "",
    );
    let dir_late = TempDir::new().unwrap();
    let mgr_late = AccountManager::from_settings_dir(dir_late.path()).with_keyring(
        std::sync::Arc::new(vibe_registry::spot::accounts::FileMockOsKeyring::new(
            dir_late.path().join("test-keyring.json"),
        )),
    );
    let late = mgr_late
        .login_interactive(None, &mut FixedLogin("+203", "333"), &server)
        .unwrap();
    server
        .check_or_join_invite(&late.session, &no_hist_invite, true)
        .unwrap();
    assert!(matches!(
        resolve_head(
            &late,
            &no_hist_peer,
            "repo-nohist",
            &key,
            None,
            None,
            false,
            &server
        ),
        Err(SpotPeerError::PriorHistoryUnavailable)
    ));
}
