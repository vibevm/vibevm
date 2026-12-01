//! Integration tests for `SPOT14-PACKAGE-MANAGER` / S18 (`PROP-088#UI-BUFFER`).

use tempfile::TempDir;
use vibe_core::spot::SpotTransportKind;
use vibe_registry::spot::accounts::{AccountManager, LoginPrompt, SpotAccountError};
use vibe_registry::spot::catalog::scan_history_window;
use vibe_registry::spot::manager::{
    BufferRowStatus, inspect_buffer_redirect, project_package_buffer,
};
use vibe_registry::spot::peers::{SpotHeadPointer, resolve_head, splice_head_pointer};
use vibe_registry::spot::transport::{MockTelegramServer, PeerId, PeerKind, TelegramTransport};
use vibe_registry::spot::wire::{
    CoverSpec, EncodeOptions, SPOT_REDIRECT_PROTOCOL, SpotDocumentKind, SpotEntryKind, SpotKey,
    SpotMetaEntry, SpotMetaSnapshot, SpotRedirectPayload, encode_document_parts,
    render_default_cover,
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

#[test]
fn spot_buffer_projection() {
    let settings = TempDir::new().unwrap();
    let mgr = AccountManager::from_settings_dir(settings.path()).with_keyring(std::sync::Arc::new(
        vibe_registry::spot::accounts::FileMockOsKeyring::new(
            settings.path().join("test-keyring.json"),
        ),
    ));
    let server = MockTelegramServer::new();
    server
        .add_user("u_buf", "+901", "BufferUser", "111", None)
        .unwrap();
    let acct = mgr
        .login_interactive(None, &mut FixedLogin("+901", "111"), &server)
        .unwrap();

    let peer_id = PeerId("peer_buf_test".into());
    server
        .seed_peer(
            peer_id.clone(),
            PeerKind::Supergroup,
            "Buffer Group",
            "",
            None,
            "u_buf",
            true,
        )
        .unwrap();
    let peer = server.get_peer_info(&acct.session, &peer_id).unwrap();
    let key = SpotKey::from_bytes([0x66u8; 32]);
    let repo_id = "repo-buf";

    // Old package outside the upcoming window (msg 1).
    let (old_pngs, old_sha) = encode_document_parts(
        &EncodeOptions {
            repo_id: repo_id.into(),
            pub_id: "pub-outside".into(),
            kind: SpotDocumentKind::Package,
            max_chunk_plaintext: 1024 * 1024,
            cover: CoverSpec::Package {
                name: "org.demo/outside".into(),
                version: "0.1.0".into(),
            },
        },
        &key,
        b"old-pkg-bytes",
    )
    .unwrap();
    let old_mref = server
        .send_document(
            &acct.session,
            &peer_id,
            "old.png",
            "image/png",
            &old_pngs[0],
            "spot:package",
        )
        .unwrap();

    // Historical META gen 0 (must be hidden!).
    let snap0 = SpotMetaSnapshot::empty(repo_id);
    let (meta0_pngs, meta0_sha) = encode_document_parts(
        &EncodeOptions {
            repo_id: repo_id.into(),
            pub_id: "meta-gen-0".into(),
            kind: SpotDocumentKind::Meta,
            max_chunk_plaintext: 1024 * 1024,
            cover: CoverSpec::Meta,
        },
        &key,
        &snap0.to_json_bytes().unwrap(),
    )
    .unwrap();
    server
        .send_document(
            &acct.session,
            &peer_id,
            "meta0.png",
            "image/png",
            &meta0_pngs[0],
            "spot:meta",
        )
        .unwrap();

    // 2-part multipart package SPLIT ACROSS the window boundary:
    // part 0 is older (falls outside window!), part 1 is inside window!
    let (multi_pngs, multi_sha) = encode_document_parts(
        &EncodeOptions {
            repo_id: repo_id.into(),
            pub_id: "pub-split".into(),
            kind: SpotDocumentKind::Package,
            max_chunk_plaintext: 64,
            cover: CoverSpec::Package {
                name: "org.demo/split".into(),
                version: "1.0.0".into(),
            },
        },
        &key,
        &[0x55u8; 100],
    )
    .unwrap();
    assert_eq!(multi_pngs.len(), 2);
    let split_m0 = server
        .send_document(
            &acct.session,
            &peer_id,
            "split-0.png",
            "image/png",
            &multi_pngs[0],
            "spot:package",
        )
        .unwrap();

    // ---- WINDOW BOUNDARY STARTS HERE (7 newest messages below!) ----
    let split_m1 = server
        .send_document(
            &acct.session,
            &peer_id,
            "split-1.png",
            "image/png",
            &multi_pngs[1],
            "spot:package",
        )
        .unwrap();

    // Unrelated chatter + unrelated PNG meme (both must be hidden!).
    server
        .send_text(&acct.session, &peer_id, "random chat message")
        .unwrap();
    let meme = render_default_cover(&["MEME"]).unwrap();
    server
        .send_document(
            &acct.session,
            &peer_id,
            "meme.png",
            "image/png",
            &meme,
            "funny pic",
        )
        .unwrap();

    // Unindexed orphan package post (present in window, NOT in META!).
    let (orphan_pngs, _) = encode_document_parts(
        &EncodeOptions {
            repo_id: repo_id.into(),
            pub_id: "pub-orphan".into(),
            kind: SpotDocumentKind::Package,
            max_chunk_plaintext: 1024 * 1024,
            cover: CoverSpec::Package {
                name: "org.demo/orphan".into(),
                version: "0.0.1".into(),
            },
        },
        &key,
        b"unindexed-bytes",
    )
    .unwrap();
    server
        .send_document(
            &acct.session,
            &peer_id,
            "orphan.png",
            "image/png",
            &orphan_pngs[0],
            "spot:package",
        )
        .unwrap();

    // Complete indexed package inside window.
    let (ok_pngs, ok_sha) = encode_document_parts(
        &EncodeOptions {
            repo_id: repo_id.into(),
            pub_id: "pub-ok".into(),
            kind: SpotDocumentKind::Package,
            max_chunk_plaintext: 1024 * 1024,
            cover: CoverSpec::Package {
                name: "org.demo/ok".into(),
                version: "2.0.0".into(),
            },
        },
        &key,
        b"ok-bytes",
    )
    .unwrap();
    let ok_mref = server
        .send_document(
            &acct.session,
            &peer_id,
            "ok.png",
            "image/png",
            &ok_pngs[0],
            "spot:package",
        )
        .unwrap();

    // Complete indexed redirect inside window pointing to `pub-outside` (must NOT fetch target on inspect!).
    let redir_payload = SpotRedirectPayload {
        torrent_b64: None,
        schema: 1,
        protocol: SPOT_REDIRECT_PROTOCOL.into(),
        target_type: SpotTransportKind::Telegram,
        target_locator: format!(
            "spot-tg://same-peer/pub-outside?parts=1&msg={}",
            old_mref.local_msg_id
        ),
        expected_doc_sha256: old_sha.clone(),
        expected_content_sha256: "1".repeat(64),
        target_pub_id: Some("pub-outside".into()),
        required_features: vec![],
    };
    let (redir_pngs, redir_sha) = encode_document_parts(
        &EncodeOptions {
            repo_id: repo_id.into(),
            pub_id: "pub-redir".into(),
            kind: SpotDocumentKind::Redirect,
            max_chunk_plaintext: 1024 * 1024,
            cover: CoverSpec::Package {
                name: "org.demo/redir".into(),
                version: "1.0.0".into(),
            },
        },
        &key,
        &redir_payload.to_json_bytes().unwrap(),
    )
    .unwrap();
    let redir_mref = server
        .send_document(
            &acct.session,
            &peer_id,
            "redir.png",
            "image/png",
            &redir_pngs[0],
            "spot:redirect",
        )
        .unwrap();

    // Current META gen 1 (also inside window, MUST be hidden from package rows!).
    let mut snap1 = SpotMetaSnapshot::empty(repo_id);
    snap1.generation = 1;
    snap1.predecessor_doc_sha256 = Some(meta0_sha);
    snap1.entries = vec![
        SpotMetaEntry {
            group: "org.demo".into(),
            name: "outside".into(),
            version: "0.1.0".into(),
            pub_id: "pub-outside".into(),
            kind: SpotEntryKind::Package,
            content_sha256: "1".repeat(64),
            doc_sha256: old_sha,
            part_count: 1,
            part_locators: vec![format!("msg:{}", old_mref.local_msg_id)],
            description: None,
        },
        SpotMetaEntry {
            group: "org.demo".into(),
            name: "split".into(),
            version: "1.0.0".into(),
            pub_id: "pub-split".into(),
            kind: SpotEntryKind::Package,
            content_sha256: "2".repeat(64),
            doc_sha256: multi_sha,
            part_count: 2,
            part_locators: vec![
                format!("msg:{}", split_m0.local_msg_id),
                format!("msg:{}", split_m1.local_msg_id),
            ],
            description: None,
        },
        SpotMetaEntry {
            group: "org.demo".into(),
            name: "ok".into(),
            version: "2.0.0".into(),
            pub_id: "pub-ok".into(),
            kind: SpotEntryKind::Package,
            content_sha256: "3".repeat(64),
            doc_sha256: ok_sha,
            part_count: 1,
            part_locators: vec![format!("msg:{}", ok_mref.local_msg_id)],
            description: Some("ready to install".into()),
        },
        SpotMetaEntry {
            group: "org.demo".into(),
            name: "redir".into(),
            version: "1.0.0".into(),
            pub_id: "pub-redir".into(),
            kind: SpotEntryKind::Redirect,
            content_sha256: "1".repeat(64),
            doc_sha256: redir_sha,
            part_count: 1,
            part_locators: vec![format!("msg:{}", redir_mref.local_msg_id)],
            description: None,
        },
    ];
    let (meta1_pngs, meta1_sha) = encode_document_parts(
        &EncodeOptions {
            repo_id: repo_id.into(),
            pub_id: "meta-gen-1".into(),
            kind: SpotDocumentKind::Meta,
            max_chunk_plaintext: 1024 * 1024,
            cover: CoverSpec::Meta,
        },
        &key,
        &snap1.to_json_bytes().unwrap(),
    )
    .unwrap();
    let meta1_mref = server
        .send_document(
            &acct.session,
            &peer_id,
            "meta1.png",
            "image/png",
            &meta1_pngs[0],
            "spot:meta",
        )
        .unwrap();
    let pointer = SpotHeadPointer::for_peer(
        &peer,
        "meta-gen-1",
        &meta1_sha,
        1,
        Some(meta1_mref.local_msg_id),
    );
    let about = splice_head_pointer("", &pointer, peer.about_limit).unwrap();
    server
        .edit_peer_about(&acct.session, &peer_id, &about)
        .unwrap();

    // Scan strictly 7 newest messages (boundary splits `pub-split`, excludes `pub-outside`).
    let window = scan_history_window(
        &acct,
        &peer_id,
        Some(7),
        10,
        false,
        None,
        Some(mgr.layout()),
        false,
        &server,
    )
    .unwrap();
    assert_eq!(window.scanned_message_count, 7);

    let head = resolve_head(
        &acct,
        &peer_id,
        repo_id,
        &key,
        Some(mgr.layout()),
        None,
        false,
        &server,
    )
    .unwrap();

    let proj = project_package_buffer(
        "buf-repo",
        &acct,
        &peer_id,
        repo_id,
        &window,
        Some(&head),
        Some(&server),
    )
    .unwrap();

    // Message count (7) != discovered rows (4: split, orphan, ok, redir) != full index (4 incl. outside).
    assert_eq!(proj.scanned_message_count, 7);
    assert_eq!(proj.discovered_version_count, 4);
    assert_eq!(proj.full_index_version_count, Some(4));

    // `pub-outside` is in full META, NOT in window -> MUST NOT appear in buffer!
    assert!(proj.rows.iter().all(|r| r.pub_id != "pub-outside"));
    // META posts & chatter & meme are completely hidden!
    assert!(proj.rows.iter().all(|r| !r.pub_id.starts_with("meta-")));

    // `pub-split` on boundary is IncompleteBoundary & NOT installable!
    let split_row = proj.rows.iter().find(|r| r.pub_id == "pub-split").unwrap();
    assert!(!split_row.installable);
    assert_eq!(
        split_row.status,
        BufferRowStatus::IncompleteBoundary {
            observed_parts: 1,
            expected_parts: 2,
        }
    );

    // `pub-orphan` is Unindexed & NOT installable!
    let orphan_row = proj.rows.iter().find(|r| r.pub_id == "pub-orphan").unwrap();
    assert!(!orphan_row.installable);
    assert!(matches!(
        orphan_row.status,
        BufferRowStatus::Unindexed { .. }
    ));

    // `pub-ok` is Installable!
    let ok_row = proj.rows.iter().find(|r| r.pub_id == "pub-ok").unwrap();
    assert!(ok_row.installable);
    assert_eq!(ok_row.status, BufferRowStatus::Installable);

    // Inspecting `pub-redir` returns its destination metadata WITHOUT fetching `pub-outside`!
    let redir_row = proj.rows.iter().find(|r| r.pub_id == "pub-redir").unwrap();
    let redir_entry = head
        .snapshot
        .entries
        .iter()
        .find(|e| e.pub_id == "pub-redir")
        .unwrap();
    let dl_before = server
        .recorded_calls()
        .unwrap()
        .into_iter()
        .filter(|c| c.op == "download_document")
        .count();
    let preview = inspect_buffer_redirect(
        &acct,
        &head.peer,
        repo_id,
        &key,
        redir_row,
        &redir_entry.part_locators,
        &server,
    )
    .unwrap();
    assert_eq!(preview.target_type, SpotTransportKind::Telegram);
    assert_eq!(preview.target_pub_id.as_deref(), Some("pub-outside"));
    let dl_after = server
        .recorded_calls()
        .unwrap()
        .into_iter()
        .filter(|c| c.op == "download_document")
        .count();
    assert_eq!(
        dl_after - dl_before,
        1,
        "inspecting redirect must download ONLY the redirect PNG and NEVER follow its target"
    );
}
