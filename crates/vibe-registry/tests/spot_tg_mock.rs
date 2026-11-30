//! Stateful mock Telegram server and TelegramTransport contract tests
//! (`PROP-086#SPOT-TRANSPORT`, `PROP-088#TG-MOCK-FIRST`).

use vibe_registry::spot::transport::{
    DEFAULT_ABOUT_LIMIT, FaultKind, FaultRule, FileMockTelegramTransport, InviteOutcome,
    InviteState, MockState, MockTelegramServer, PeerId, PeerKind, PeerRights, TelegramError,
    TelegramTransport,
};
use vibe_registry::spot::wire::{
    CoverSpec, EncodeOptions, SpotDocumentKind, SpotKey, decode_document_parts,
    encode_document_parts,
};

#[test]
fn spot_tg_mock_two_accounts_and_invariants() {
    let server = MockTelegramServer::new();
    server
        .add_user("u_alice", "+10000000001", "Alice", "11111", None)
        .unwrap();
    server
        .add_user(
            "u_bob",
            "+10000000002",
            "Bob",
            "22222",
            Some("two-factor-secret".into()),
        )
        .unwrap();

    // 1. Multi-account login with code & 2FA; secret tokens redacted; server revoke vs local forget.
    let chal_a = server.start_login("+10000000001").unwrap();
    assert!(!chal_a.requires_2fa);
    assert_eq!(format!("{}", chal_a.challenge_id), "[REDACTED]");
    assert_eq!(
        server.complete_login(&chal_a, "wrong", None),
        Err(TelegramError::InvalidCode)
    );
    let (sess_a, info_a) = server.complete_login(&chal_a, "11111", None).unwrap();
    assert_eq!(info_a.user_id, "u_alice");
    assert_eq!(format!("{sess_a}"), "[REDACTED]");

    let chal_b = server.start_login("+10000000002").unwrap();
    assert!(chal_b.requires_2fa);
    assert_eq!(
        server.complete_login(&chal_b, "22222", None),
        Err(TelegramError::Password2faRequired)
    );
    assert_eq!(
        server.complete_login(&chal_b, "22222", Some("wrong")),
        Err(TelegramError::InvalidPassword)
    );
    let (sess_b, info_b) = server
        .complete_login(&chal_b, "22222", Some("two-factor-secret"))
        .unwrap();
    assert_eq!(info_b.user_id, "u_bob");

    // Second independent session for Alice: revoking one leaves the other valid.
    let chal_a2 = server.start_login("+10000000001").unwrap();
    let (sess_a2, _) = server.complete_login(&chal_a2, "11111", None).unwrap();
    server.revoke_session(&sess_a2).unwrap();
    assert_eq!(
        server.check_session(&sess_a2),
        Err(TelegramError::SessionRevoked)
    );
    assert_eq!(server.check_session(&sess_a).unwrap().user_id, "u_alice");

    // 2. All 4 peer types supported; DirectDialog explicitly refused.
    assert_eq!(
        server.create_peer(&sess_a, PeerKind::DirectDialog, "DM", ""),
        Err(TelegramError::UnsupportedDirectDialog)
    );
    let (pub_ch, _) = server
        .create_peer(&sess_a, PeerKind::PublicChannel, "Public", "hello")
        .unwrap();
    assert_eq!(
        server
            .resolve_public_peer(&sess_b, pub_ch.username.as_deref().unwrap())
            .unwrap()
            .id,
        pub_ch.id
    );
    let (priv_ch, priv_inv) = server
        .create_peer(&sess_a, PeerKind::PrivateChannel, "Private", "keep this")
        .unwrap();
    let (sg, _sg_inv) = server
        .create_peer(&sess_a, PeerKind::Supergroup, "Super", "sg")
        .unwrap();
    assert_eq!(sg.kind, PeerKind::Supergroup);

    // 3. BasicGroup: distinct per-account message_ids + lossless SPOT14-PNG transfer!
    let (bg, bg_inv) = server
        .create_peer(&sess_a, PeerKind::BasicGroup, "Basic Spot", "group note")
        .unwrap();
    assert!(matches!(
        server
            .check_or_join_invite(&sess_b, &bg_inv, false)
            .unwrap(),
        InviteOutcome::NeedsJoinConsent { .. }
    ));
    assert!(matches!(
        server.check_or_join_invite(&sess_b, &bg_inv, true).unwrap(),
        InviteOutcome::Joined(_)
    ));
    assert!(matches!(
        server.check_or_join_invite(&sess_b, &bg_inv, true).unwrap(),
        InviteOutcome::AlreadyMember(_)
    ));

    let spot_key = SpotKey::from_bytes([0x77; 32]);
    let (png_parts, doc_digest) = encode_document_parts(
        &EncodeOptions {
            repo_id: "bg-repo".into(),
            pub_id: "pub-bg-001".into(),
            kind: SpotDocumentKind::Meta,
            max_chunk_plaintext: 65536,
            cover: CoverSpec::Meta,
        },
        &spot_key,
        b"{\"hello\":\"basic-group\"}",
    )
    .unwrap();
    let sent_a = server
        .send_document(
            &sess_a,
            &bg.id,
            "meta-0.png",
            "image/png",
            &png_parts[0],
            "[vibe-spot meta pub-bg-001 0/1]",
        )
        .unwrap();
    let page_b = server.get_history_page(&sess_b, &bg.id, None, 20).unwrap();
    assert_eq!(page_b.messages.len(), 1);
    let msg_b = &page_b.messages[0];
    assert_ne!(
        sent_a.local_msg_id, msg_b.local_msg_id,
        "BasicGroup MUST assign distinct per-account local message IDs"
    );
    let dl_bytes = server
        .download_document(&sess_b, &bg.id, &msg_b.document.as_ref().unwrap().doc_id)
        .unwrap();
    assert_eq!(dl_bytes, png_parts[0], "PNG document must be lossless");
    let decoded = decode_document_parts(
        &[dl_bytes.as_slice()],
        &spot_key,
        Some("bg-repo"),
        Some("pub-bg-001"),
        Some(SpotDocumentKind::Meta),
    )
    .unwrap();
    assert_eq!(decoded.doc_sha256, doc_digest);

    // 4. Invite states: PendingApproval blocks reads until approved; ExpiredOrRevoked; hidden prior history.
    server
        .set_invite_state(&priv_inv, InviteState::RequiresApproval)
        .unwrap();
    assert_eq!(
        server
            .check_or_join_invite(&sess_b, &priv_inv, true)
            .unwrap(),
        InviteOutcome::PendingApproval
    );
    assert_eq!(
        server.get_history_page(&sess_b, &priv_ch.id, None, 10),
        Err(TelegramError::PendingApproval)
    );
    server
        .approve_join_request(&priv_ch.id, "u_bob", PeerRights::reader_only())
        .unwrap();
    assert_eq!(
        server
            .get_history_page(&sess_b, &priv_ch.id, None, 10)
            .unwrap()
            .messages
            .len(),
        0
    );
    server
        .set_invite_state(&priv_inv, InviteState::Expired)
        .unwrap();
    let no_hist_inv = server
        .seed_peer(
            PeerId("peer_no_hist".into()),
            PeerKind::PrivateChannel,
            "No Prior History",
            "",
            None,
            "u_alice",
            false,
        )
        .unwrap();
    server
        .send_text(&sess_a, &PeerId("peer_no_hist".into()), "before bob joined")
        .unwrap();
    assert!(matches!(
        server
            .check_or_join_invite(&sess_b, &no_hist_inv, true)
            .unwrap(),
        InviteOutcome::Joined(_)
    ));
    assert!(
        server
            .get_history_page(&sess_b, &PeerId("peer_no_hist".into()), None, 10)
            .unwrap()
            .messages
            .is_empty(),
        "prior_history_visible=false must hide messages sent before join"
    );

    // 5. About length limit & per-operation rights (send_document allowed, edit_about denied).
    let too_long = "x".repeat(DEFAULT_ABOUT_LIMIT + 1);
    assert_eq!(
        server.edit_peer_about(&sess_a, &priv_ch.id, &too_long),
        Err(TelegramError::AboutTooLong {
            limit: DEFAULT_ABOUT_LIMIT,
            actual: DEFAULT_ABOUT_LIMIT + 1,
        })
    );
    let mut partial_rights = PeerRights::reader_only();
    partial_rights.send_document = true;
    partial_rights.delete_own_message = true;
    server
        .set_rights(&priv_ch.id, "u_bob", partial_rights)
        .unwrap();
    let bob_doc = server
        .send_document(
            &sess_b,
            &priv_ch.id,
            "p.png",
            "image/png",
            &png_parts[0],
            "doc",
        )
        .unwrap();
    let alice_doc = server
        .send_text(&sess_a, &priv_ch.id, "unrelated alice post")
        .unwrap();
    assert_eq!(
        server.edit_peer_about(&sess_b, &priv_ch.id, "new pointer"),
        Err(TelegramError::PermissionDenied {
            op: "edit_peer_about",
        })
    );
    let del = server
        .delete_messages(
            &sess_b,
            &priv_ch.id,
            &[bob_doc.local_msg_id, alice_doc.local_msg_id],
        )
        .unwrap();
    assert_eq!(del.deleted, vec![bob_doc.local_msg_id]);
    assert_eq!(del.refused, vec![alice_doc.local_msg_id]);

    // 6. Fault injection: FLOOD_WAIT and TimeoutAfterWrite (write persists on server!).
    server
        .push_fault(FaultRule {
            user_id: Some("u_alice".into()),
            op: "send_text".into(),
            kind: FaultKind::FloodWait(12),
        })
        .unwrap();
    assert_eq!(
        server.send_text(&sess_a, &priv_ch.id, "rate limited"),
        Err(TelegramError::FloodWait { seconds: 12 })
    );
    server
        .push_fault(FaultRule {
            user_id: Some("u_alice".into()),
            op: "edit_peer_about".into(),
            kind: FaultKind::TimeoutAfterWrite,
        })
        .unwrap();
    assert_eq!(
        server.edit_peer_about(&sess_a, &priv_ch.id, "persisted-despite-timeout"),
        Err(TelegramError::TimeoutAfterWrite)
    );
    assert_eq!(
        server.get_peer_info(&sess_a, &priv_ch.id).unwrap().about,
        "persisted-despite-timeout"
    );

    // 7. Cross-process file-backed mock transport shares state between independent instances.
    let tmp = tempfile::tempdir().unwrap();
    let state_file = tmp.path().join("mock-tg.json");
    let t1 = FileMockTelegramTransport::new(&state_file);
    let t2 = FileMockTelegramTransport::new(&state_file);
    let mut seed = MockState::new();
    seed.add_user("u_writer", "+10000000010", "Writer", "33333", None);
    seed.add_user("u_reader", "+10000000011", "Reader", "44444", None);
    t1.init_state(&seed).unwrap();
    let c1 = t1.start_login("+10000000010").unwrap();
    let (s1, _) = t1.complete_login(&c1, "33333", None).unwrap();
    let (peer, inv) = t1
        .create_peer(&s1, PeerKind::PrivateChannel, "Shared", "about-v1")
        .unwrap();
    t1.send_document(
        &s1,
        &peer.id,
        "part.png",
        "image/png",
        &png_parts[0],
        "shared",
    )
    .unwrap();

    let c2 = t2.start_login("+10000000011").unwrap();
    let (s2, _) = t2.complete_login(&c2, "44444", None).unwrap();
    assert!(matches!(
        t2.check_or_join_invite(&s2, &inv, true).unwrap(),
        InviteOutcome::Joined(_)
    ));
    let hist = t2.get_history_page(&s2, &peer.id, None, 10).unwrap();
    assert_eq!(hist.messages.len(), 1);
    let bytes = t2
        .download_document(
            &s2,
            &peer.id,
            &hist.messages[0].document.as_ref().unwrap().doc_id,
        )
        .unwrap();
    assert_eq!(bytes, png_parts[0]);
}
