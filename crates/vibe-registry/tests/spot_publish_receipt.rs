//! Integration tests for `SPOT14-PUBLISH` / S16 (`PROP-086#SPOT-RIGHTS`,
//! `#SPOT-PUBLISH`, `#SPOT-RECOVERY`).

use std::sync::atomic::{AtomicBool, Ordering};

use tempfile::TempDir;
use vibe_registry::spot::accounts::{AccountManager, LoginPrompt, SpotAccountError};
use vibe_registry::spot::peers::resolve_head;
use vibe_registry::spot::publish::{
    CreateRepoRequest, PublishPackageRequest, SpotPublishError, create_spot_repo, publish_package,
};
use vibe_registry::spot::transport::{
    AccountInfo, AuthChallenge, DeleteOutcome, DocumentId, FaultKind, FaultRule, HistoryPage,
    InviteOutcome, MessageRef, MockTelegramServer, PeerId, PeerInfo, PeerKind, PeerRights,
    SessionToken, TelegramError, TelegramMessage, TelegramTransport,
};
use vibe_registry::spot::wire::{SpotKey, render_default_cover};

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

fn make_pkg_dir(name: &str, version: &str, body: &str) -> TempDir {
    let dir = TempDir::new().unwrap();
    std::fs::write(
        dir.path().join("vibe.toml"),
        format!(
            "[package]\ngroup = \"org.demo\"\nname = \"{name}\"\nversion = \"{version}\"\nkind = \"flow\"\ndescription = \"pub test\"\n"
        ),
    )
    .unwrap();
    std::fs::create_dir_all(dir.path().join("vibevm/vibespecs")).unwrap();
    std::fs::write(dir.path().join("vibevm/vibespecs/doc.md"), body).unwrap();
    dir
}

/// Transport wrapper that deterministically triggers a racing concurrent writer (Bob)
/// right when Alice finishes uploading META and is about to edit `about`.
struct RacingWriterTransport<'a> {
    inner: &'a MockTelegramServer,
    armed: AtomicBool,
    bob_action: Box<dyn Fn() + Send + Sync + 'a>,
}

impl TelegramTransport for RacingWriterTransport<'_> {
    fn start_login(&self, phone: &str) -> Result<AuthChallenge, TelegramError> {
        self.inner.start_login(phone)
    }
    fn complete_login(
        &self,
        c: &AuthChallenge,
        code: &str,
        pw: Option<&str>,
    ) -> Result<(SessionToken, AccountInfo), TelegramError> {
        self.inner.complete_login(c, code, pw)
    }
    fn check_session(&self, s: &SessionToken) -> Result<AccountInfo, TelegramError> {
        self.inner.check_session(s)
    }
    fn revoke_session(&self, s: &SessionToken) -> Result<(), TelegramError> {
        self.inner.revoke_session(s)
    }
    fn resolve_public_peer(&self, s: &SessionToken, u: &str) -> Result<PeerInfo, TelegramError> {
        self.inner.resolve_public_peer(s, u)
    }
    fn check_or_join_invite(
        &self,
        s: &SessionToken,
        h: &str,
        join: bool,
    ) -> Result<InviteOutcome, TelegramError> {
        self.inner.check_or_join_invite(s, h, join)
    }
    fn create_peer(
        &self,
        s: &SessionToken,
        k: PeerKind,
        t: &str,
        a: &str,
    ) -> Result<(PeerInfo, String), TelegramError> {
        self.inner.create_peer(s, k, t, a)
    }
    fn get_peer_info(&self, s: &SessionToken, p: &PeerId) -> Result<PeerInfo, TelegramError> {
        self.inner.get_peer_info(s, p)
    }
    fn edit_peer_about(&self, s: &SessionToken, p: &PeerId, a: &str) -> Result<(), TelegramError> {
        self.inner.edit_peer_about(s, p, a)
    }
    fn edit_peer_title(&self, s: &SessionToken, p: &PeerId, t: &str) -> Result<(), TelegramError> {
        self.inner.edit_peer_title(s, p, t)
    }
    fn delete_peer(&self, s: &SessionToken, p: &PeerId) -> Result<(), TelegramError> {
        self.inner.delete_peer(s, p)
    }
    fn send_document(
        &self,
        s: &SessionToken,
        p: &PeerId,
        f: &str,
        m: &str,
        b: &[u8],
        cap: &str,
    ) -> Result<MessageRef, TelegramError> {
        let res = self.inner.send_document(s, p, f, m, b, cap)?;
        if f.starts_with("meta-") && self.armed.swap(false, Ordering::SeqCst) {
            // Bob wins the race and advances the head RIGHT BEFORE Alice re-checks & edits `about`!
            (self.bob_action)();
        }
        Ok(res)
    }
    fn send_text(
        &self,
        s: &SessionToken,
        p: &PeerId,
        t: &str,
    ) -> Result<MessageRef, TelegramError> {
        self.inner.send_text(s, p, t)
    }
    fn get_history_page(
        &self,
        s: &SessionToken,
        p: &PeerId,
        before: Option<u64>,
        limit: usize,
    ) -> Result<HistoryPage, TelegramError> {
        self.inner.get_history_page(s, p, before, limit)
    }
    fn get_message_by_id(
        &self,
        s: &SessionToken,
        p: &PeerId,
        id: u64,
    ) -> Result<Option<TelegramMessage>, TelegramError> {
        self.inner.get_message_by_id(s, p, id)
    }
    fn download_document(
        &self,
        s: &SessionToken,
        p: &PeerId,
        d: &DocumentId,
    ) -> Result<Vec<u8>, TelegramError> {
        self.inner.download_document(s, p, d)
    }
    fn delete_messages(
        &self,
        s: &SessionToken,
        p: &PeerId,
        ids: &[u64],
    ) -> Result<DeleteOutcome, TelegramError> {
        self.inner.delete_messages(s, p, ids)
    }
}

#[test]
fn spot_publish_receipt() {
    let dir_a = TempDir::new().unwrap();
    let dir_b = TempDir::new().unwrap();
    let dir_c = TempDir::new().unwrap();
    let cover_dir = TempDir::new().unwrap();
    let server = MockTelegramServer::new();

    server
        .add_user("u_alice", "+701", "Alice", "111", None)
        .unwrap();
    server
        .add_user("u_bob", "+702", "Bob", "222", None)
        .unwrap();
    server
        .add_user("u_post_only", "+703", "PostOnly", "333", None)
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
    let mgr_c = AccountManager::from_settings_dir(dir_c.path()).with_keyring(std::sync::Arc::new(
        vibe_registry::spot::accounts::FileMockOsKeyring::new(
            dir_c.path().join("test-keyring.json"),
        ),
    ));
    let alice = mgr_a
        .login_interactive(None, &mut FixedLogin("+701", "111"), &server)
        .unwrap();
    let bob = mgr_b
        .login_interactive(None, &mut FixedLogin("+702", "222"), &server)
        .unwrap();
    let post_only = mgr_c
        .login_interactive(None, &mut FixedLogin("+703", "333"), &server)
        .unwrap();

    let created = create_spot_repo(
        &mgr_a,
        &alice,
        &CreateRepoRequest {
            data_endpoint: None,
            alias: "pub-spot".into(),
            kind: PeerKind::Supergroup,
            title: "Publish Repo".into(),
            initial_about: "Unrelated group bio.".into(),
            repo_id: Some("repo-pub-1".into()),
            op_id: Some("init-pub".into()),
            export_access_to: None,
        },
        false,
        &server,
    )
    .unwrap();
    let peer_id = created.peer.id.clone();
    let repo_id = created.repo_id.clone();
    let key_rec = mgr_a.load_repo_key(&created.key_ref).unwrap();
    let key = SpotKey::from_base64(&key_rec.key_b64.0).unwrap();

    server
        .add_member_with_rights(&peer_id, "u_bob", PeerRights::full_admin())
        .unwrap();
    // `post_only` can send documents, but CANNOT edit `about`!
    server
        .add_member_with_rights(
            &peer_id,
            "u_post_only",
            PeerRights {
                send_document: true,
                edit_about: false,
                ..PeerRights::reader_only()
            },
        )
        .unwrap();

    // 1. Publish alpha@1.0.0 with custom external PNG cover + TimeoutAfterWrite reconciliation + FLOOD_WAIT!
    let custom_cover = cover_dir.path().join("custom.png");
    std::fs::write(&custom_cover, render_default_cover(&["CUSTOM"]).unwrap()).unwrap();
    let alpha_v1 = make_pkg_dir("alpha", "1.0.0", "# alpha v1\n");

    server
        .push_fault(FaultRule {
            user_id: Some("u_alice".into()),
            op: "send_document".into(),
            kind: FaultKind::TimeoutAfterWrite,
        })
        .unwrap();
    server
        .push_fault(FaultRule {
            user_id: Some("u_alice".into()),
            op: "edit_peer_about".into(),
            kind: FaultKind::FloodWait(1),
        })
        .unwrap();

    let send_docs_before = server
        .recorded_calls()
        .unwrap()
        .into_iter()
        .filter(|c| c.op == "send_document")
        .count();
    let pub_res = publish_package(
        &alice,
        mgr_a.layout(),
        &key,
        &PublishPackageRequest {
            torrent: None,
            filename: None,
            new_meta: false,
            zip: false,
            repo_id: repo_id.clone(),
            peer_id: peer_id.clone(),
            package_dir: alpha_v1.path().to_path_buf(),
            custom_cover_png: Some(custom_cover.clone()),
            description: Some("first release".into()),
            max_chunk_plaintext: 1024 * 1024,
            op_id: Some("op-alpha-1".into()),
            replace: false,
            delete_old: false,
            presentation_only_update: false,
        },
        false,
        &server,
    )
    .unwrap();
    assert!(!pub_res.idempotent_noop);
    assert_eq!(pub_res.meta_generation, 1);
    assert_eq!(pub_res.part_msg_ids.len(), 1);
    // Verify TimeoutAfterWrite reconciled WITHOUT sending a duplicate package PNG!
    // Only the package is sent: the existing channel META was edited, not posted.
    assert!(pub_res.meta_reused);
    let send_docs_after = server
        .recorded_calls()
        .unwrap()
        .into_iter()
        .filter(|c| c.op == "send_document")
        .count();
    assert_eq!(
        send_docs_after - send_docs_before,
        1,
        "timeout reconciliation must not duplicate package PNG send"
    );
    assert!(
        !alpha_v1.path().join("custom.png").exists(),
        "external cover must never enter package source directory"
    );

    // 2. Idempotent repeat of identical coordinate + content does NOT bump META!
    let idem = publish_package(
        &alice,
        mgr_a.layout(),
        &key,
        &PublishPackageRequest {
            torrent: None,
            filename: None,
            new_meta: false,
            zip: false,
            repo_id: repo_id.clone(),
            peer_id: peer_id.clone(),
            package_dir: alpha_v1.path().to_path_buf(),
            custom_cover_png: None,
            description: Some("first release".into()),
            max_chunk_plaintext: 1024 * 1024,
            op_id: Some("op-alpha-repeat".into()),
            replace: false,
            delete_old: false,
            presentation_only_update: false,
        },
        false,
        &server,
    )
    .unwrap();
    assert!(idem.idempotent_noop);
    assert_eq!(idem.meta_generation, 1);

    // 3. Presentation-only cover update preserves exact content_sha256 while updating cover/description!
    let pres = publish_package(
        &alice,
        mgr_a.layout(),
        &key,
        &PublishPackageRequest {
            torrent: None,
            filename: None,
            new_meta: false,
            zip: false,
            repo_id: repo_id.clone(),
            peer_id: peer_id.clone(),
            package_dir: alpha_v1.path().to_path_buf(),
            custom_cover_png: None,
            description: Some("updated cover".into()),
            max_chunk_plaintext: 1024 * 1024,
            op_id: Some("op-alpha-pres".into()),
            replace: false,
            delete_old: false,
            presentation_only_update: true,
        },
        false,
        &server,
    )
    .unwrap();
    assert_eq!(pres.content_sha256, pub_res.content_sha256);
    assert_eq!(pres.meta_generation, 2);

    // 4. Different content at same coordinate is rejected!
    let alpha_v1_mutated = make_pkg_dir("alpha", "1.0.0", "# TAMPERED DIFFERENT CONTENT\n");
    assert!(matches!(
        publish_package(
            &alice,
            mgr_a.layout(),
            &key,
            &PublishPackageRequest {
                torrent: None,
                filename: None,
                new_meta: false,
                zip: false,
                repo_id: repo_id.clone(),
                peer_id: peer_id.clone(),
                package_dir: alpha_v1_mutated.path().to_path_buf(),
                custom_cover_png: None,
                description: None,
                max_chunk_plaintext: 1024 * 1024,
                op_id: None,
                replace: false,
                delete_old: false,
                presentation_only_update: false,
            },
            false,
            &server,
        ),
        Err(SpotPublishError::CoordinateContentConflict { .. })
    ));

    // 5. Per-operation Telegram rights: `post_only` can send docs, denied on `edit_peer_about`!
    // Must report `SentNotIndexed` and leave previous head untouched!
    let gamma_v1 = make_pkg_dir("gamma", "1.0.0", "# gamma\n");
    let head_before_denied =
        resolve_head(&alice, &peer_id, &repo_id, &key, None, None, false, &server).unwrap();
    let denied = publish_package(
        &post_only,
        mgr_c.layout(),
        &key,
        &PublishPackageRequest {
            torrent: None,
            filename: None,
            new_meta: false,
            zip: false,
            repo_id: repo_id.clone(),
            peer_id: peer_id.clone(),
            package_dir: gamma_v1.path().to_path_buf(),
            custom_cover_png: None,
            description: None,
            max_chunk_plaintext: 1024 * 1024,
            op_id: Some("op-gamma-denied".into()),
            replace: false,
            delete_old: false,
            presentation_only_update: false,
        },
        false,
        &server,
    )
    .expect_err("edit_peer_about denied must return SentNotIndexed");
    assert!(matches!(
        denied,
        SpotPublishError::SentNotIndexed {
            failed_step: "edit_peer_about",
            ref sent_part_msg_ids,
            ref meta_msg_ids,
            ..
        } if !sent_part_msg_ids.is_empty() && !meta_msg_ids.is_empty()
    ));
    let head_after_denied =
        resolve_head(&alice, &peer_id, &repo_id, &key, None, None, false, &server).unwrap();
    assert_eq!(head_after_denied.doc_sha256, head_before_denied.doc_sha256);

    // 6. Two-writer race (disjoint coordinates): Bob commits `beta@1.0.0` while Alice publishes
    // `delta@1.0.0` -> Alice detects divergence, rebases cleanly, BOTH survive in fresh full META!
    let beta_dir = make_pkg_dir("beta", "1.0.0", "# beta by bob\n");
    let delta_dir = make_pkg_dir("delta", "1.0.0", "# delta by alice\n");
    let racing_disjoint = RacingWriterTransport {
        inner: &server,
        armed: AtomicBool::new(true),
        bob_action: Box::new(|| {
            publish_package(
                &bob,
                mgr_b.layout(),
                &key,
                &PublishPackageRequest {
                    torrent: None,
                    filename: None,
                    new_meta: false,
                    zip: false,
                    repo_id: repo_id.clone(),
                    peer_id: peer_id.clone(),
                    package_dir: beta_dir.path().to_path_buf(),
                    custom_cover_png: None,
                    description: Some("bob concurrent".into()),
                    max_chunk_plaintext: 1024 * 1024,
                    op_id: Some("op-bob-beta".into()),
                    replace: false,
                    delete_old: false,
                    presentation_only_update: false,
                },
                false,
                &server,
            )
            .unwrap();
        }),
    };
    let alice_rebased = publish_package(
        &alice,
        mgr_a.layout(),
        &key,
        &PublishPackageRequest {
            torrent: None,
            filename: None,
            new_meta: false,
            zip: false,
            repo_id: repo_id.clone(),
            peer_id: peer_id.clone(),
            package_dir: delta_dir.path().to_path_buf(),
            custom_cover_png: None,
            description: Some("alice concurrent".into()),
            max_chunk_plaintext: 1024 * 1024,
            op_id: Some("op-alice-delta".into()),
            replace: false,
            delete_old: false,
            presentation_only_update: false,
        },
        false,
        &racing_disjoint,
    )
    .unwrap();
    assert!(alice_rebased.rebased_concurrent_head);
    let final_head =
        resolve_head(&bob, &peer_id, &repo_id, &key, None, None, false, &server).unwrap();
    let names: Vec<&str> = final_head
        .snapshot
        .entries
        .iter()
        .map(|e| e.name.as_str())
        .collect();
    assert!(names.contains(&"alpha"));
    assert!(names.contains(&"beta"));
    assert!(names.contains(&"delta"));
    assert!(final_head.peer.about.contains("Unrelated group bio."));

    // 7. Two-writer race (CONFLICTING same coordinate with different bytes): MUST refuse cleanly!
    let clash_bob = make_pkg_dir("clash", "1.0.0", "# bob wins\n");
    let clash_alice = make_pkg_dir("clash", "1.0.0", "# alice different bytes\n");
    let racing_conflict = RacingWriterTransport {
        inner: &server,
        armed: AtomicBool::new(true),
        bob_action: Box::new(|| {
            publish_package(
                &bob,
                mgr_b.layout(),
                &key,
                &PublishPackageRequest {
                    torrent: None,
                    filename: None,
                    new_meta: false,
                    zip: false,
                    repo_id: repo_id.clone(),
                    peer_id: peer_id.clone(),
                    package_dir: clash_bob.path().to_path_buf(),
                    custom_cover_png: None,
                    description: None,
                    max_chunk_plaintext: 1024 * 1024,
                    op_id: Some("op-bob-clash".into()),
                    replace: false,
                    delete_old: false,
                    presentation_only_update: false,
                },
                false,
                &server,
            )
            .unwrap();
        }),
    };
    assert!(matches!(
        publish_package(
            &alice,
            mgr_a.layout(),
            &key,
            &PublishPackageRequest {
                torrent: None,
                filename: None,
                new_meta: false,
                zip: false,
                repo_id: repo_id.clone(),
                peer_id: peer_id.clone(),
                package_dir: clash_alice.path().to_path_buf(),
                custom_cover_png: None,
                description: None,
                max_chunk_plaintext: 1024 * 1024,
                op_id: Some("op-alice-clash".into()),
                replace: false,
                delete_old: false,
                presentation_only_update: false,
            },
            false,
            &racing_conflict,
        ),
        Err(SpotPublishError::HeadDivergedConflict { .. })
    ));
}
