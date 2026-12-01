//! Batch contracts exercised through the real stateful Telegram mock and archive wire.
#[path = "batch_pacing_tests.rs"]
mod pacing_tests;
use super::{
    BatchPublishItem, BatchPublishOutcome, BatchPublishRequest, CreateRepoRequest,
    SpotPublishError, publish_batch_with_sleeper,
};
use crate::spot::accounts::{AccountManager, LoginPrompt, PinnedAccount, SpotAccountError};
use crate::spot::peers::{VerifiedHead, resolve_head};
use crate::spot::progress::{self, Phase};
use crate::spot::transport::{
    FaultKind, FaultRule, MockTelegramServer, PeerId, PeerKind, TelegramMessage, TelegramTransport,
};
use crate::spot::wire::{SpotKey, SpotProtection};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tempfile::TempDir;
struct Prompt;
impl LoginPrompt for Prompt {
    fn prompt_phone(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some("+701".into()))
    }
    fn prompt_code(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some("111".into()))
    }
    fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(None)
    }
}
struct Fixture {
    _home: TempDir,
    packages: Vec<TempDir>,
    accounts: AccountManager,
    account: PinnedAccount,
    server: MockTelegramServer,
    protection: SpotProtection,
    repo_id: String,
    peer_id: PeerId,
}
impl Fixture {
    fn new(mode: &str) -> Self {
        let home = tempfile::tempdir().unwrap();
        let accounts = AccountManager::from_settings_dir(home.path()).with_keyring(Arc::new(
            crate::spot::accounts::FileMockOsKeyring::new(home.path().join("keyring.json")),
        ));
        let server = MockTelegramServer::new();
        server
            .add_user("author", "+701", "Author", "111", None)
            .unwrap();
        let account = accounts
            .login_interactive(None, &mut Prompt, &server)
            .unwrap();
        let req = CreateRepoRequest {
            data_endpoint: None,
            alias: "batch".into(),
            kind: PeerKind::PrivateChannel,
            title: "Batch tests".into(),
            initial_about: String::new(),
            repo_id: None,
            op_id: None,
            export_access_to: None,
        };
        let created = if mode == "encrypted" {
            super::create_spot_repo(&accounts, &account, &req, false, &server).unwrap()
        } else {
            req.create_plain(&accounts, &account, mode == "raw", false, &server)
                .unwrap()
        };
        let protection = match mode {
            "encrypted" => {
                let record = accounts.load_repo_key(&created.key_ref).unwrap();
                SpotProtection::Encrypted(SpotKey::from_base64(&record.key_b64.0).unwrap())
            }
            "raw" => SpotProtection::Raw,
            _ => SpotProtection::Plain,
        };
        let packages = ["one", "two", "three"].into_iter().map(|name| {
            let dir = tempfile::tempdir().unwrap();
            std::fs::write(dir.path().join("vibe.toml"), format!(
                "[package]\ngroup='org.demo'\nname='{name}'\nversion='1.0.0'\nkind='flow'\ndescription='batch fixture'\n"
            )).unwrap();
            std::fs::create_dir_all(dir.path().join("vibevm/vibespecs")).unwrap();
            std::fs::write(dir.path().join("vibevm/vibespecs/doc.md"), name).unwrap();
            dir
        }).collect();
        server.clear_calls().unwrap();
        Self {
            _home: home,
            packages,
            accounts,
            account,
            server,
            protection,
            repo_id: created.repo_id,
            peer_id: created.peer.id,
        }
    }
    fn request(&self) -> BatchPublishRequest {
        BatchPublishRequest {
            repo_id: self.repo_id.clone(),
            peer_id: self.peer_id.clone(),
            items: self
                .packages
                .iter()
                .map(|dir| BatchPublishItem {
                    package_dir: dir.path().into(),
                    filename: None,
                    custom_cover_png: None,
                    description: None,
                    entities: Vec::new(),
                    replace: false,
                    delete_old: false,
                    zip: false,
                })
                .collect(),
            new_meta: false,
            delay_min_ms: 0,
            delay_max_ms: 0,
            max_chunk_plaintext: 1024 * 1024,
        }
    }
    fn publish(&self, req: &BatchPublishRequest) -> Result<BatchPublishOutcome, SpotPublishError> {
        publish_batch_with_sleeper(
            &self.account,
            self.accounts.layout(),
            &self.protection,
            req,
            false,
            &self.server,
            &mut |_| panic!("zero-delay batch must not sleep"),
        )
    }
    fn head(&self) -> VerifiedHead {
        resolve_head(
            &self.account,
            &self.peer_id,
            &self.repo_id,
            &self.protection,
            Some(self.accounts.layout()),
            None,
            false,
            &self.server,
        )
        .unwrap()
    }
    fn messages(&self) -> Vec<TelegramMessage> {
        self.server
            .get_history_page(&self.account.session, &self.peer_id, None, 100)
            .unwrap()
            .messages
    }
    fn writes(&self) -> Vec<String> {
        self.server
            .recorded_calls()
            .unwrap()
            .into_iter()
            .filter_map(|call| {
                matches!(
                    call.op.as_str(),
                    "send_document"
                        | "send_text"
                        | "edit_message_document"
                        | "edit_message_caption"
                        | "edit_peer_about"
                        | "delete_messages"
                )
                .then_some(call.op)
            })
            .collect()
    }
    fn change(&self, index: usize) {
        std::fs::write(
            self.packages[index].path().join("vibevm/vibespecs/doc.md"),
            "changed package content",
        )
        .unwrap();
    }
}
#[test]
fn batch_three_packages_share_one_verified_generation_in_every_protection_mode() {
    for mode in ["plain", "encrypted", "raw"] {
        let f = Fixture::new(mode);
        let before = f.head();
        f.server.clear_calls().unwrap();
        let result = f.publish(&f.request()).unwrap();
        assert!(result.failed.is_empty(), "{mode}: {:?}", result.failed);
        assert_eq!(result.succeeded.len(), 3, "{mode}");
        assert_eq!(result.meta_generation, before.snapshot.generation + 1);
        assert_eq!(result.meta_msg_id, before.pointer.msg_id);
        assert_eq!(
            result.succeeded.iter().map(|s| s.index).collect::<Vec<_>>(),
            [1, 2, 3]
        );
        assert_eq!(
            result
                .succeeded
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>(),
            ["one", "two", "three"]
        );
        for item in &result.succeeded {
            assert_eq!(item.part_msg_ids.len(), 1, "{mode}");
            assert!(!item.idempotent_noop);
        }
        let writes = f.writes();
        assert_eq!(
            writes.iter().filter(|op| *op == "send_document").count(),
            3,
            "{mode}: {writes:?}"
        );
        assert_eq!(
            writes
                .iter()
                .filter(|op| *op == "edit_message_document")
                .count(),
            1
        );
        assert_eq!(
            writes.iter().filter(|op| *op == "edit_peer_about").count(),
            1
        );
        assert_eq!(
            f.messages().len(),
            4,
            "3 payload posts plus reused META: {mode}"
        );
        let after = f.head();
        assert_eq!(after.snapshot.generation, result.meta_generation);
        assert_eq!(after.snapshot.entries.len(), 3);
        for item in &result.succeeded {
            let entry = after
                .snapshot
                .entries
                .iter()
                .find(|e| e.name == item.name)
                .unwrap();
            assert_eq!(entry.pub_id, item.pub_id);
            assert_eq!(entry.content_sha256, item.content_sha256);
            assert_eq!(entry.doc_sha256, item.doc_sha256);
        }
    }
}
#[test]
fn batch_new_meta_posts_exactly_one_additional_document() {
    let f = Fixture::new("plain");
    let before = f.head();
    f.server.clear_calls().unwrap();
    let mut req = f.request();
    req.new_meta = true;
    let result = f.publish(&req).unwrap();
    assert_ne!(result.meta_msg_id, before.pointer.msg_id);
    assert_eq!(result.meta_generation, before.snapshot.generation + 1);
    let writes = f.writes();
    assert_eq!(writes.iter().filter(|op| *op == "send_document").count(), 4);
    assert!(!writes.iter().any(|op| op == "edit_message_document"));
    assert_eq!(f.messages().len(), 5);
    assert_eq!(f.head().snapshot.entries.len(), 3);
}
#[test]
fn batch_second_item_preflight_errors_send_zero_messages() {
    for invalid in ["manifest", "filename", "cover", "caption", "duplicate"] {
        let f = Fixture::new("plain");
        let mut req = f.request();
        match invalid {
            "manifest" => {
                std::fs::write(f.packages[1].path().join("vibe.toml"), "not toml [").unwrap()
            }
            "filename" => req.items[1].filename = Some("../escape.png".into()),
            "cover" => {
                let path = f.packages[1].path().join("bad.png");
                std::fs::write(&path, "not an image").unwrap();
                req.items[1].custom_cover_png = Some(path);
            }
            "caption" => req.items[1].description = Some("x".repeat(2000)),
            _ => req.items[1].package_dir = req.items[0].package_dir.clone(),
        }
        assert!(
            f.publish(&req).is_err(),
            "invalid {invalid} must fail preflight"
        );
        assert!(f.writes().is_empty(), "{invalid}: {:?}", f.writes());
        assert_eq!(f.messages().len(), 1, "{invalid} uploaded a payload");
        assert!(f.head().snapshot.entries.is_empty());
    }
}
#[test]
fn batch_existing_coordinate_conflict_is_preflight_not_partial_upload() {
    let f = Fixture::new("encrypted");
    let mut initial = f.request();
    initial.items = vec![initial.items[1].clone()];
    f.publish(&initial).unwrap();
    f.change(1);
    let before = f.head();
    f.server.clear_calls().unwrap();
    let error = f.publish(&f.request()).unwrap_err();
    assert!(matches!(
        error,
        SpotPublishError::CoordinateContentConflict { .. }
    ));
    assert!(f.writes().is_empty());
    assert_eq!(f.head().snapshot, before.snapshot);
    assert_eq!(f.messages().len(), 2);
}
#[test]
fn batch_third_item_upload_failure_indexes_only_first_two() {
    for mode in ["plain", "encrypted", "raw"] {
        let f = Fixture::new(mode);
        let server = f.server.clone();
        let _scope = progress::scope(Arc::new(move |phase| {
            if matches!(phase, Phase::BatchItem { index: 3, .. }) {
                server
                    .push_fault(FaultRule {
                        user_id: None,
                        op: "send_document".into(),
                        kind: FaultKind::Disconnected,
                    })
                    .unwrap();
            }
        }));
        let before = f.head().snapshot.generation;
        let result = f.publish(&f.request()).unwrap();
        assert_eq!(
            result.succeeded.iter().map(|s| s.index).collect::<Vec<_>>(),
            [1, 2]
        );
        assert_eq!(result.failed.len(), 1);
        assert_eq!(result.failed[0].index, 3);
        assert_eq!(result.failed[0].package_dir, f.packages[2].path());
        assert!(!result.failed[0].error.is_empty());
        assert!(result.failed[0].sent_part_msg_ids.is_empty());
        assert_eq!(result.meta_generation, before + 1);
        let head = f.head();
        assert_eq!(
            head.snapshot
                .entries
                .iter()
                .map(|e| e.name.as_str())
                .collect::<Vec<_>>(),
            ["one", "two"]
        );
        assert_eq!(f.messages().len(), 3);
        assert_eq!(
            f.writes()
                .iter()
                .filter(|op| *op == "edit_message_document")
                .count(),
            1
        );
    }
}
#[test]
fn batch_all_uploads_fail_without_meta_mutation() {
    let f = Fixture::new("plain");
    let before = f.head();
    f.server.clear_calls().unwrap();
    let server = f.server.clone();
    let _scope = progress::scope(Arc::new(move |phase| {
        if matches!(phase, Phase::BatchItem { .. }) {
            server
                .push_fault(FaultRule {
                    user_id: None,
                    op: "send_document".into(),
                    kind: FaultKind::Disconnected,
                })
                .unwrap();
        }
    }));
    let result = f.publish(&f.request()).unwrap();
    assert!(result.succeeded.is_empty());
    assert_eq!(
        result.failed.iter().map(|s| s.index).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert_eq!(result.meta_generation, before.snapshot.generation);
    assert!(result.deleted_old_msg_ids.is_empty());
    assert!(f.writes().iter().all(|op| op == "send_document"));
    assert_eq!(f.messages().len(), 1);
    assert_eq!(f.head().snapshot, before.snapshot);
}
#[test]
fn batch_replace_deletes_only_after_consolidated_meta_readback() {
    let f = Fixture::new("encrypted");
    let initial = f.publish(&f.request()).unwrap();
    let old_ids: Vec<_> = initial
        .succeeded
        .iter()
        .flat_map(|s| s.part_msg_ids.clone())
        .collect();
    for i in 0..3 {
        f.change(i);
    }
    let mut req = f.request();
    for item in &mut req.items {
        item.replace = true;
        item.delete_old = true;
    }
    f.server.clear_calls().unwrap();
    let result = f.publish(&req).unwrap();
    assert!(result.failed.is_empty());
    assert!(result.cleanup_errors.is_empty());
    assert!(result.succeeded.iter().all(|s| s.replaced_existing));
    let mut deleted = result.deleted_old_msg_ids.clone();
    deleted.sort_unstable();
    let mut expected = old_ids.clone();
    expected.sort_unstable();
    assert_eq!(deleted, expected);
    let calls = f.server.recorded_calls().unwrap();
    let edit = calls
        .iter()
        .position(|c| c.op == "edit_peer_about")
        .unwrap();
    let delete = calls
        .iter()
        .position(|c| c.op == "delete_messages")
        .unwrap();
    assert!(edit < delete);
    assert!(
        calls[edit + 1..delete]
            .iter()
            .any(|c| c.op == "download_document"),
        "verified META must be downloaded before any old message is deleted"
    );
    assert_eq!(
        calls
            .iter()
            .filter(|c| c.op == "edit_message_document")
            .count(),
        1
    );
    assert_eq!(f.messages().len(), 4);
    for id in old_ids {
        assert!(
            f.server
                .get_message_by_id(&f.account.session, &f.peer_id, id)
                .unwrap()
                .is_none()
        );
    }
    assert_eq!(f.head().snapshot.generation, initial.meta_generation + 1);
}
#[test]
fn batch_corrupt_saved_meta_never_deletes_superseded_payloads() {
    let f = Fixture::new("plain");
    let initial = f.publish(&f.request()).unwrap();
    let meta_id = initial.meta_msg_id.unwrap();
    for i in 0..3 {
        f.change(i);
    }
    let mut req = f.request();
    for item in &mut req.items {
        item.replace = true;
        item.delete_old = true;
    }
    let server = f.server.clone();
    let session = f.account.session.clone();
    let peer = f.peer_id.clone();
    let _scope = progress::scope(Arc::new(move |phase| {
        if matches!(phase, Phase::VerifyIndex(_)) {
            server
                .edit_message_document(
                    &session,
                    &peer,
                    meta_id,
                    "meta-corrupt.png",
                    "image/png",
                    b"corrupt saved META",
                    "META",
                )
                .unwrap();
        }
    }));
    f.server.clear_calls().unwrap();
    assert!(f.publish(&req).is_err());
    assert!(!f.writes().iter().any(|op| op == "delete_messages"));
    for item in initial.succeeded {
        for id in item.part_msg_ids {
            assert!(
                f.server
                    .get_message_by_id(&f.account.session, &f.peer_id, id)
                    .unwrap()
                    .is_some()
            );
        }
    }
}
#[test]
fn batch_idempotent_items_do_not_upload_or_advance_meta() {
    let f = Fixture::new("plain");
    let initial = f.publish(&f.request()).unwrap();
    f.server.clear_calls().unwrap();
    let again = f.publish(&f.request()).unwrap();
    assert_eq!(again.meta_generation, initial.meta_generation);
    assert_eq!(again.succeeded.len(), 3);
    assert!(again.succeeded.iter().all(|s| s.idempotent_noop));
    assert!(again.failed.is_empty());
    assert!(f.writes().is_empty());
}
#[test]
fn batch_raw_zip_payloads_keep_individual_filenames() {
    let f = Fixture::new("raw");
    let mut req = f.request();
    for (i, item) in req.items.iter_mut().enumerate() {
        item.zip = true;
        item.filename = Some(format!("release-{i}.zip"));
    }
    let result = f.publish(&req).unwrap();
    for (i, item) in result.succeeded.iter().enumerate() {
        let msg = f
            .server
            .get_message_by_id(&f.account.session, &f.peer_id, item.part_msg_ids[0])
            .unwrap()
            .unwrap();
        let doc = msg.document.unwrap();
        assert_eq!(doc.filename, format!("release-{i}.zip"));
        assert_eq!(doc.mime_type, "application/zip");
        let bytes = f
            .server
            .download_document(&f.account.session, &f.peer_id, &doc.doc_id)
            .unwrap();
        assert!(bytes.starts_with(b"PK"));
    }
    assert_eq!(f.head().snapshot.entries.len(), 3);
}
#[test]
fn batch_delay_events_and_sleeper_occur_between_items_only() {
    for (min, max, low, high) in [
        (7, 19, 7, 19),
        (100, 8, 8, 8),
        (90_000, 99_000, 60_000, 60_000),
    ] {
        let f = Fixture::new("plain");
        let mut req = f.request();
        req.delay_min_ms = min;
        req.delay_max_ms = max;
        let timeline = Arc::new(Mutex::new(Vec::<String>::new()));
        let log = timeline.clone();
        let _scope = progress::scope(Arc::new(move |phase| match phase {
            Phase::BatchItem { index, total, .. } => {
                assert_eq!(total, 3);
                log.lock().unwrap().push(format!("item:{index}"));
            }
            Phase::BatchDelay {
                millis,
                next_index,
                total,
            } => {
                assert_eq!(total, 3);
                assert!((low..=high).contains(&millis));
                log.lock()
                    .unwrap()
                    .push(format!("delay:{next_index}:{millis}"));
            }
            _ => {}
        }));
        let mut sleeps = Vec::new();
        let result = publish_batch_with_sleeper(
            &f.account,
            f.accounts.layout(),
            &f.protection,
            &req,
            false,
            &f.server,
            &mut |duration: Duration| {
                let millis = duration.as_millis() as u64;
                assert!((low..=high).contains(&millis));
                timeline.lock().unwrap().push(format!("sleep:{millis}"));
                sleeps.push(millis);
            },
        )
        .unwrap();
        assert_eq!(result.succeeded.len(), 3);
        assert_eq!(sleeps.len(), 2);
        assert_eq!(
            *timeline.lock().unwrap(),
            vec![
                "item:1".into(),
                format!("delay:2:{}", sleeps[0]),
                format!("sleep:{}", sleeps[0]),
                "item:2".into(),
                format!("delay:3:{}", sleeps[1]),
                format!("sleep:{}", sleeps[1]),
                "item:3".into(),
            ]
        );
    }
}
#[test]
fn batch_zero_max_disables_delay_even_with_positive_minimum() {
    let f = Fixture::new("plain");
    let mut req = f.request();
    req.delay_min_ms = 50;
    let _scope = progress::scope(Arc::new(|phase| {
        assert!(!matches!(phase, Phase::BatchDelay { .. }));
    }));
    assert_eq!(f.publish(&req).unwrap().succeeded.len(), 3);
}
