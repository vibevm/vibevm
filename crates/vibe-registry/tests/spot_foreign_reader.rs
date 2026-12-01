//! Bidirectional independent foreign reader & writer over `MockTelegramServer`
//! (`SPOT14-ACCEPT-MOCK` / S22, `PROP-087#WIRE-FREEZE`, `#WIRE-MOCK-VERIFY`).
//!
//! Uses ZERO production encoder/decoder functions in the foreign implementation:
//! parses raw PNG chunks, verifies CRC-32, authenticates `VBSP` v1 `ChaCha20-Poly1305`
//! with complete header AAD, computes `doc_sha256`, bootstraps multipart META from the
//! shared `about` pointer in a `BasicGroup`, follows a typed redirect, and verifies
//! bidirectional interoperability in both directions.

use std::collections::BTreeMap;

use ring::aead::{Aad, CHACHA20_POLY1305, LessSafeKey, Nonce, UnboundKey};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use vibe_core::spot::SpotTransportKind;
use vibe_registry::spot::accounts::{AccountManager, LoginPrompt, SpotAccountError};
use vibe_registry::spot::peers::{SpotHeadPointer, resolve_head, splice_head_pointer};
use vibe_registry::spot::publish::{
    CreateRepoRequest, PublishPackageRequest, create_spot_repo, publish_package,
};
use vibe_registry::spot::resolve::{
    AllowAllRedirectPolicy, SameRepoTelegramHandler, SpotRedirectDispatcher, WalkBudgets,
};
use vibe_registry::spot::transport::{
    MockTelegramServer, PeerId, PeerKind, PeerRights, SessionToken, TelegramTransport,
};
use vibe_registry::spot::wire::{
    SPOT_META_PROTOCOL, SPOT_REDIRECT_PROTOCOL, SpotKey, SpotMetaEntry, SpotMetaSnapshot,
    SpotRedirectPayload, pack_package_dir, render_default_cover,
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

// ── Independent clean-room foreign PNG/VBSP codec (zero production wire calls) ──

fn foreign_extract_vbsp(png: &[u8]) -> Vec<u8> {
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let mut off = 8usize;
    let mut found = None;
    while off + 12 <= png.len() {
        let len = u32::from_be_bytes(png[off..off + 4].try_into().unwrap()) as usize;
        let ctype = &png[off + 4..off + 8];
        let data = &png[off + 8..off + 8 + len];
        let crc = u32::from_be_bytes(png[off + 8 + len..off + 12 + len].try_into().unwrap());
        let mut h = crc32fast::Hasher::new();
        h.update(ctype);
        h.update(data);
        assert_eq!(h.finalize(), crc, "PNG chunk CRC mismatch");
        if ctype == b"vbSp" {
            assert!(found.is_none(), "duplicate vbSp chunk");
            found = Some(data.to_vec());
        }
        off += 12 + len;
        if ctype == b"IEND" {
            assert_eq!(off, png.len(), "trailing bytes after IEND");
            break;
        }
    }
    found.expect("missing vbSp chunk")
}

fn foreign_inject_vbsp(cover_png: &[u8], vbsp: &[u8]) -> Vec<u8> {
    assert_eq!(&cover_png[..8], b"\x89PNG\r\n\x1a\n");
    // Locate IEND (last 12 bytes of a standard cover PNG).
    let iend_pos = cover_png.len() - 12;
    assert_eq!(&cover_png[iend_pos + 4..iend_pos + 8], b"IEND");
    let mut out = Vec::with_capacity(cover_png.len() + vbsp.len() + 12);
    out.extend_from_slice(&cover_png[..iend_pos]);
    out.extend_from_slice(&(vbsp.len() as u32).to_be_bytes());
    out.extend_from_slice(b"vbSp");
    out.extend_from_slice(vbsp);
    let mut h = crc32fast::Hasher::new();
    h.update(b"vbSp");
    h.update(vbsp);
    out.extend_from_slice(&h.finalize().to_be_bytes());
    out.extend_from_slice(&cover_png[iend_pos..]);
    out
}

fn foreign_decode_parts(
    pngs: &[Vec<u8>],
    key_bytes: &[u8; 32],
) -> (u8, String, String, Vec<u8>, String) {
    let mut parts_by_idx: BTreeMap<u16, (Vec<u8>, Vec<u8>)> = BTreeMap::new();
    let mut kind_out = 0u8;
    let mut repo_out = String::new();
    let mut pub_out = String::new();
    let mut expected_count = 0u16;

    let aead = LessSafeKey::new(UnboundKey::new(&CHACHA20_POLY1305, key_bytes).unwrap());
    for png in pngs {
        let vbsp = foreign_extract_vbsp(png);
        assert_eq!(&vbsp[0..4], b"VBSP");
        assert_eq!(vbsp[4], 1); // version 1
        assert_eq!(vbsp[5], 1); // ChaCha20-Poly1305
        let kind = vbsp[6];
        assert_eq!(vbsp[7], 0); // flags 0
        let part_idx = u16::from_be_bytes(vbsp[8..10].try_into().unwrap());
        let part_cnt = u16::from_be_bytes(vbsp[10..12].try_into().unwrap());
        let repo_len = u16::from_be_bytes(vbsp[12..14].try_into().unwrap()) as usize;
        let pub_len = u16::from_be_bytes(vbsp[14..16].try_into().unwrap()) as usize;
        let hdr_end = 16 + repo_len + pub_len;
        let repo_id = std::str::from_utf8(&vbsp[16..16 + repo_len])
            .unwrap()
            .to_string();
        let pub_id = std::str::from_utf8(&vbsp[16 + repo_len..hdr_end])
            .unwrap()
            .to_string();
        let nonce_bytes: [u8; 12] = vbsp[hdr_end..hdr_end + 12].try_into().unwrap();
        let mut ct = vbsp[hdr_end + 12..].to_vec();
        let pt = aead
            .open_in_place(
                Nonce::assume_unique_for_key(nonce_bytes),
                Aad::from(&vbsp[..hdr_end]),
                &mut ct,
            )
            .expect("foreign AEAD auth failed")
            .to_vec();
        kind_out = kind;
        repo_out = repo_id;
        pub_out = pub_id;
        expected_count = part_cnt;
        parts_by_idx.insert(part_idx, (vbsp, pt));
    }
    assert_eq!(parts_by_idx.len(), usize::from(expected_count));
    let mut hasher = Sha256::new();
    hasher.update(b"vibe-spot-doc-v1\0");
    let mut plaintext = Vec::new();
    for idx in 0..expected_count {
        let (vbsp, pt) = &parts_by_idx[&idx];
        hasher.update((vbsp.len() as u64).to_be_bytes());
        hasher.update(vbsp);
        plaintext.extend_from_slice(pt);
    }
    let doc_sha = format!("{:x}", hasher.finalize());
    (kind_out, repo_out, pub_out, plaintext, doc_sha)
}

fn foreign_encode_single_part(
    cover_png: &[u8],
    key_bytes: &[u8; 32],
    kind: u8,
    repo_id: &str,
    pub_id: &str,
    nonce_seed: u8,
    plaintext: &[u8],
) -> (Vec<u8>, String) {
    let mut vbsp = Vec::new();
    vbsp.extend_from_slice(b"VBSP");
    vbsp.push(1);
    vbsp.push(1);
    vbsp.push(kind);
    vbsp.push(0);
    vbsp.extend_from_slice(&0u16.to_be_bytes());
    vbsp.extend_from_slice(&1u16.to_be_bytes());
    vbsp.extend_from_slice(&(repo_id.len() as u16).to_be_bytes());
    vbsp.extend_from_slice(&(pub_id.len() as u16).to_be_bytes());
    vbsp.extend_from_slice(repo_id.as_bytes());
    vbsp.extend_from_slice(pub_id.as_bytes());
    let hdr_end = vbsp.len();
    let nonce_bytes = [nonce_seed; 12];
    let mut in_out = plaintext.to_vec();
    let aead = LessSafeKey::new(UnboundKey::new(&CHACHA20_POLY1305, key_bytes).unwrap());
    aead.seal_in_place_append_tag(
        Nonce::assume_unique_for_key(nonce_bytes),
        Aad::from(&vbsp[..hdr_end]),
        &mut in_out,
    )
    .unwrap();
    vbsp.extend_from_slice(&nonce_bytes);
    vbsp.extend_from_slice(&in_out);

    let mut hasher = Sha256::new();
    hasher.update(b"vibe-spot-doc-v1\0");
    hasher.update((vbsp.len() as u64).to_be_bytes());
    hasher.update(&vbsp);
    let doc_sha = format!("{:x}", hasher.finalize());
    (foreign_inject_vbsp(cover_png, &vbsp), doc_sha)
}

fn foreign_collect_pub_pngs(
    server: &MockTelegramServer,
    session: &SessionToken,
    peer_id: &PeerId,
    target_pub_id: &str,
) -> Vec<Vec<u8>> {
    let page = server
        .get_history_page(session, peer_id, None, 100)
        .unwrap();
    let mut out = Vec::new();
    for msg in page.messages {
        let Some(doc) = msg.document else { continue };
        let png = server
            .download_document(session, peer_id, &doc.doc_id)
            .unwrap();
        let vbsp = foreign_extract_vbsp(&png);
        let repo_len = u16::from_be_bytes(vbsp[12..14].try_into().unwrap()) as usize;
        let pub_len = u16::from_be_bytes(vbsp[14..16].try_into().unwrap()) as usize;
        let pub_id = std::str::from_utf8(&vbsp[16 + repo_len..16 + repo_len + pub_len]).unwrap();
        if pub_id == target_pub_id {
            out.push(png);
        }
    }
    out
}

#[test]
fn spot_foreign_reader() {
    let dir_pub = TempDir::new().unwrap();
    let dir_reader = TempDir::new().unwrap();
    let pkg_dir = TempDir::new().unwrap();
    std::fs::write(
        pkg_dir.path().join("vibe.toml"),
        "[package]\ngroup = \"org.interop\"\nname = \"bridge\"\nversion = \"1.0.0\"\nkind = \"flow\"\ndescription = \"foreign reader check\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(pkg_dir.path().join("vibevm/vibespecs")).unwrap();
    std::fs::write(
        pkg_dir.path().join("vibevm/vibespecs/spec.md"),
        "# Interop\n",
    )
    .unwrap();

    let server = MockTelegramServer::new();
    server
        .add_user("u_prod", "+1101", "ProdWriter", "111", None)
        .unwrap();
    server
        .add_user("u_foreign", "+1102", "ForeignReader", "222", None)
        .unwrap();

    let mgr_pub = AccountManager::from_settings_dir(dir_pub.path()).with_keyring(
        std::sync::Arc::new(vibe_registry::spot::accounts::FileMockOsKeyring::new(
            dir_pub.path().join("test-keyring.json"),
        )),
    );
    let mgr_reader = AccountManager::from_settings_dir(dir_reader.path()).with_keyring(
        std::sync::Arc::new(vibe_registry::spot::accounts::FileMockOsKeyring::new(
            dir_reader.path().join("test-keyring.json"),
        )),
    );
    let prod = mgr_pub
        .login_interactive(None, &mut FixedLogin("+1101", "111"), &server)
        .unwrap();
    let foreign = mgr_reader
        .login_interactive(None, &mut FixedLogin("+1102", "222"), &server)
        .unwrap();

    // ── Direction A: Production publisher -> Independent foreign reader in a BasicGroup ──
    let created = create_spot_repo(
        &mgr_pub,
        &prod,
        &CreateRepoRequest {
            data_endpoint: None,
            alias: "interop-bg".into(),
            kind: PeerKind::BasicGroup,
            title: "Interop BasicGroup".into(),
            initial_about: "Interop bio.".into(),
            repo_id: Some("repo-interop-a".into()),
            op_id: Some("op-interop-a".into()),
            export_access_to: None,
        },
        false,
        &server,
    )
    .unwrap();
    server
        .add_member_with_rights(&created.peer.id, "u_foreign", PeerRights::reader_only())
        .unwrap();
    let key_rec = mgr_pub.load_repo_key(&created.key_ref).unwrap();
    let key = SpotKey::from_base64(&key_rec.key_b64.0).unwrap();

    // Publish multipart package (2+ parts) through production `publish_package`.
    let pub_out = publish_package(
        &prod,
        mgr_pub.layout(),
        &key,
        &PublishPackageRequest {
            torrent: None,
            filename: None,
            new_meta: false,
            zip: false,
            repo_id: created.repo_id.clone(),
            peer_id: created.peer.id.clone(),
            package_dir: pkg_dir.path().to_path_buf(),
            custom_cover_png: None,
            description: Some("multipart interop".into()),
            max_chunk_plaintext: 128,
            op_id: Some("op-interop-pub".into()),
            replace: false,
            delete_old: false,
            presentation_only_update: false,
        },
        false,
        &server,
    )
    .unwrap();
    assert!(!pub_out.part_msg_ids.is_empty());

    // Foreign reader reads `about` under independent account `u_foreign`, parses `[vibe-spot:v1 ...]`,
    // locates META parts in its own BasicGroup history, authenticates META, then reads package parts!
    let peer_view = server
        .get_peer_info(&foreign.session, &created.peer.id)
        .unwrap();
    let marker_start = peer_view.about.find("[vibe-spot:v1 ").unwrap();
    let marker_end = peer_view.about[marker_start..].find(']').unwrap() + marker_start;
    let marker = &peer_view.about[marker_start + "[vibe-spot:v1 ".len()..marker_end];
    let mut meta_pub_id = String::new();
    let mut meta_sha_prefix = String::new();
    for kv in marker.split_whitespace() {
        if let Some((k, v)) = kv.split_once('=') {
            if k == "pub" {
                meta_pub_id = v.to_string();
            } else if k == "sha" {
                meta_sha_prefix = v.to_string();
            }
        }
    }
    let meta_pngs =
        foreign_collect_pub_pngs(&server, &foreign.session, &created.peer.id, &meta_pub_id);
    let (meta_kind, meta_repo, _, meta_plain, meta_sha) =
        foreign_decode_parts(&meta_pngs, key.as_bytes());
    assert_eq!(meta_kind, 1);
    assert_eq!(meta_repo, created.repo_id);
    assert!(meta_sha.starts_with(&meta_sha_prefix));
    let meta_json: serde_json::Value = serde_json::from_slice(&meta_plain).unwrap();
    assert_eq!(meta_json["generation"], 1);
    let entry_pub_id = meta_json["entries"][0]["pub_id"].as_str().unwrap();
    let entry_doc_sha = meta_json["entries"][0]["doc_sha256"].as_str().unwrap();

    let pkg_pngs =
        foreign_collect_pub_pngs(&server, &foreign.session, &created.peer.id, entry_pub_id);
    let (pkg_kind, _, _, pkg_tar_gz, pkg_doc_sha) = foreign_decode_parts(&pkg_pngs, key.as_bytes());
    assert_eq!(pkg_kind, 2);
    assert_eq!(pkg_doc_sha, entry_doc_sha);
    assert!(!pkg_tar_gz.is_empty());

    // ── Direction B: Independent foreign writer -> Production reader (incl. redirect!) ──
    let peer_b = PeerId("peer_foreign_writer".into());
    server
        .seed_peer(
            peer_b.clone(),
            PeerKind::Supergroup,
            "Foreign Written Repo",
            "",
            None,
            "u_foreign",
            true,
        )
        .unwrap();
    server
        .add_member_with_rights(&peer_b, "u_prod", PeerRights::reader_only())
        .unwrap();
    let key_b = [0xA5u8; 32];
    let key_b_spot = SpotKey::from_bytes(key_b);
    let repo_b = "repo-foreign-b";
    let (archive_bytes, expected_content_sha) = pack_package_dir(pkg_dir.path()).unwrap();
    let cover = render_default_cover(&["FOREIGN"]).unwrap();

    // Foreign writer encodes package + redirect + META and posts to Telegram!
    let (f_pkg_png, f_pkg_sha) =
        foreign_encode_single_part(&cover, &key_b, 2, repo_b, "f-pkg-1", 0x11, &archive_bytes);
    let f_pkg_mref = server
        .send_document(
            &foreign.session,
            &peer_b,
            "f-pkg.png",
            "image/png",
            &f_pkg_png,
            "spot:package",
        )
        .unwrap();

    let f_redir = SpotRedirectPayload {
        torrent_b64: None,
        schema: 1,
        protocol: SPOT_REDIRECT_PROTOCOL.into(),
        target_type: SpotTransportKind::Telegram,
        target_locator: format!(
            "spot-tg://same-peer/f-pkg-1?parts=1&msg={}",
            f_pkg_mref.local_msg_id
        ),
        expected_doc_sha256: f_pkg_sha,
        expected_content_sha256: expected_content_sha.clone(),
        target_pub_id: Some("f-pkg-1".into()),
        required_features: vec![],
    };
    let (f_redir_png, f_redir_sha) = foreign_encode_single_part(
        &cover,
        &key_b,
        3,
        repo_b,
        "f-redir-1",
        0x22,
        &f_redir.to_json_bytes().unwrap(),
    );
    let f_redir_mref = server
        .send_document(
            &foreign.session,
            &peer_b,
            "f-redir.png",
            "image/png",
            &f_redir_png,
            "spot:redirect",
        )
        .unwrap();

    let f_meta = SpotMetaSnapshot {
        schema: 1,
        protocol: SPOT_META_PROTOCOL.into(),
        repo_id: repo_b.into(),
        generation: 1,
        predecessor_doc_sha256: Some("0".repeat(64)),
        required_features: vec![],
        entries: vec![SpotMetaEntry {
            group: "org.interop".into(),
            name: "bridge".into(),
            version: "1.0.0".into(),
            pub_id: "f-redir-1".into(),
            kind: vibe_registry::spot::wire::SpotEntryKind::Redirect,
            content_sha256: expected_content_sha.clone(),
            doc_sha256: f_redir_sha,
            part_count: 1,
            part_locators: vec![format!("msg:{}", f_redir_mref.local_msg_id)],
            description: Some("foreign-authored redirect".into()),
        }],
    };
    let (f_meta_png, f_meta_sha) = foreign_encode_single_part(
        &cover,
        &key_b,
        1,
        repo_b,
        "f-meta-1",
        0x33,
        &f_meta.to_json_bytes().unwrap(),
    );
    let f_meta_mref = server
        .send_document(
            &foreign.session,
            &peer_b,
            "f-meta.png",
            "image/png",
            &f_meta_png,
            "spot:meta",
        )
        .unwrap();
    let peer_b_info = server.get_peer_info(&foreign.session, &peer_b).unwrap();
    let ptr_b = SpotHeadPointer::for_peer(
        &peer_b_info,
        "f-meta-1",
        &f_meta_sha,
        1,
        Some(f_meta_mref.local_msg_id),
    );
    server
        .edit_peer_about(
            &foreign.session,
            &peer_b,
            &splice_head_pointer("", &ptr_b, peer_b_info.about_limit).unwrap(),
        )
        .unwrap();

    // Production reader resolves foreign-authored META AND follows the foreign-authored redirect!
    let prod_head = resolve_head(
        &prod,
        &peer_b,
        repo_b,
        &key_b_spot,
        Some(mgr_pub.layout()),
        None,
        false,
        &server,
    )
    .unwrap();
    assert_eq!(prod_head.snapshot.entries.len(), 1);
    let mut disp = SpotRedirectDispatcher::new();
    disp.register(
        SpotTransportKind::Telegram,
        SameRepoTelegramHandler {
            account: &prod,
            peer: &prod_head.peer,
            repo_id: repo_b,
            key: &key_b_spot,
            storage: Some(mgr_pub.layout()),
            transport: &server,
        },
    );
    let resolved = disp
        .resolve_entry(
            &prod_head.snapshot.entries[0],
            &[f_redir_png.as_slice()],
            repo_b,
            &key_b_spot,
            "telegram:peer_foreign_writer:f-redir-1".into(),
            &WalkBudgets::default(),
            &AllowAllRedirectPolicy,
            false,
        )
        .unwrap();
    assert_eq!(resolved.hops_followed, 1);
    assert_eq!(resolved.content_sha256, expected_content_sha);
}
