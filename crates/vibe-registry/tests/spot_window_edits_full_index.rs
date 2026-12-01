//! Integration tests for `SPOT14-PACKAGE-MANAGER` / S19 (`PROP-088#UI-PACKAGE`,
//! `PROP-086#SPOT-RECOVERY`).

use std::sync::Arc;

use tempfile::TempDir;
use vibe_registry::spot::accounts::{AccountManager, LoginPrompt, SpotAccountError};
use vibe_registry::spot::catalog::{SpotCatalogClient, scan_history_window};
use vibe_registry::spot::manager::{
    SpotManagerError, buffer_publish_package, buffer_remove_from_index, buffer_update_cover,
    buffer_update_description, execute_physical_message_delete, plan_physical_message_delete,
    project_package_buffer,
};
use vibe_registry::spot::peers::resolve_head;
use vibe_registry::spot::publish::{CreateRepoRequest, PublishPackageRequest, create_spot_repo};
use vibe_registry::spot::transport::{
    FaultKind, FaultRule, MockTelegramServer, PeerKind, PeerRights, TelegramTransport,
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

fn pkg_dir(name: &str, version: &str, body: &str) -> TempDir {
    let dir = TempDir::new().unwrap();
    std::fs::write(
        dir.path().join("vibe.toml"),
        format!(
            "[package]\ngroup = \"org.demo\"\nname = \"{name}\"\nversion = \"{version}\"\nkind = \"flow\"\ndescription = \"pkg\"\n"
        ),
    )
    .unwrap();
    std::fs::create_dir_all(dir.path().join("vibevm/vibespecs")).unwrap();
    std::fs::write(dir.path().join("vibevm/vibespecs/a.md"), body).unwrap();
    dir
}

#[test]
fn spot_window_edits_full_index() {
    let dir_a = TempDir::new().unwrap();
    let dir_b = TempDir::new().unwrap();
    let export_dir = TempDir::new().unwrap();
    let cover_dir = TempDir::new().unwrap();
    let server = Arc::new(MockTelegramServer::new());

    server
        .add_user("u_a", "+911", "Author", "111", None)
        .unwrap();
    server
        .add_user("u_b", "+912", "ReaderB", "222", None)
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
    let acct_a = mgr_a
        .login_interactive(None, &mut FixedLogin("+911", "111"), server.as_ref())
        .unwrap();
    let acct_b = mgr_b
        .login_interactive(None, &mut FixedLogin("+912", "222"), server.as_ref())
        .unwrap();

    let export_path = export_dir.path().join("repo.spot-access.json");
    let created = create_spot_repo(
        &mgr_a,
        &acct_a,
        &CreateRepoRequest {
            data_endpoint: None,
            alias: "crud-spot".into(),
            kind: PeerKind::Supergroup,
            title: "CRUD Repo".into(),
            initial_about: "Bio.".into(),
            repo_id: Some("repo-crud-full".into()),
            op_id: Some("init-crud".into()),
            export_access_to: Some(export_path.clone()),
        },
        false,
        server.as_ref(),
    )
    .unwrap();
    let peer_id = created.peer.id.clone();
    let repo_id = created.repo_id.clone();
    let key_rec = mgr_a.load_repo_key(&created.key_ref).unwrap();
    let key = SpotKey::from_base64(&key_rec.key_b64.0).unwrap();

    server
        .add_member_with_rights(&peer_id, "u_b", PeerRights::reader_only())
        .unwrap();
    let imported_b = mgr_b.import_access_file(&export_path, "crud-spot").unwrap();

    // 1. Publish `ancient@1.0.0` FIRST, then 22 chatter messages so `ancient` is FAR OUTSIDE depth=5!
    let ancient_dir = pkg_dir("ancient", "1.0.0", "# ancient content\n");
    let ancient_pub = buffer_publish_package(
        &acct_a,
        mgr_a.layout(),
        &key,
        &PublishPackageRequest {
            torrent: None,
            filename: None,
            new_meta: false,
            zip: false,
            repo_id: repo_id.clone(),
            peer_id: peer_id.clone(),
            package_dir: ancient_dir.path().to_path_buf(),
            custom_cover_png: None,
            description: Some("oldest package".into()),
            max_chunk_plaintext: 1024 * 1024,
            op_id: Some("op-ancient".into()),
            replace: false,
            delete_old: false,
            presentation_only_update: false,
        },
        false,
        server.as_ref(),
    )
    .unwrap();

    for i in 1..=22u32 {
        server
            .send_text(&acct_a.session, &peer_id, &format!("shared chatter #{i}"))
            .unwrap();
    }

    // 2. Publish `recent@1.0.0` inside the short window!
    let recent_v1 = pkg_dir("recent", "1.0.0", "# recent v1\n");
    let recent_pub = buffer_publish_package(
        &acct_a,
        mgr_a.layout(),
        &key,
        &PublishPackageRequest {
            torrent: None,
            filename: None,
            new_meta: false,
            zip: false,
            repo_id: repo_id.clone(),
            peer_id: peer_id.clone(),
            package_dir: recent_v1.path().to_path_buf(),
            custom_cover_png: None,
            description: Some("v1".into()),
            max_chunk_plaintext: 1024 * 1024,
            op_id: Some("op-recent-1".into()),
            replace: false,
            delete_old: false,
            presentation_only_update: false,
        },
        false,
        server.as_ref(),
    )
    .unwrap();

    // Confirm short window (depth=5) sees `recent@1.0.0`, NOT `ancient@1.0.0`.
    let w5 = scan_history_window(
        &acct_a,
        &peer_id,
        Some(5),
        10,
        false,
        None,
        Some(mgr_a.layout()),
        false,
        server.as_ref(),
    )
    .unwrap();
    let head_before = resolve_head(
        &acct_a,
        &peer_id,
        &repo_id,
        &key,
        Some(mgr_a.layout()),
        None,
        false,
        server.as_ref(),
    )
    .unwrap();
    let buf = project_package_buffer(
        "crud-spot",
        &acct_a,
        &peer_id,
        &repo_id,
        &w5,
        Some(&head_before),
        Some(server.as_ref()),
    )
    .unwrap();
    assert_eq!(buf.discovered_version_count, 1);
    assert_eq!(buf.full_index_version_count, Some(2));
    assert_eq!(buf.rows[0].name.as_deref(), Some("recent"));

    // 3. Update cover & description in short window -> preserves `content_sha256` AND `ancient@1.0.0`!
    let custom_cover = cover_dir.path().join("new-cover.png");
    std::fs::write(&custom_cover, render_default_cover(&["NEW"]).unwrap()).unwrap();
    let cover_upd = buffer_update_cover(
        &acct_a,
        mgr_a.layout(),
        &peer_id,
        &repo_id,
        &key,
        recent_v1.path().to_path_buf(),
        Some(custom_cover),
        Some("refreshed cover".into()),
        false,
        false,
        server.as_ref(),
    )
    .unwrap();
    assert_eq!(cover_upd.content_sha256, recent_pub.content_sha256);

    buffer_update_description(
        &acct_a,
        mgr_a.layout(),
        &peer_id,
        &repo_id,
        &key,
        "org.demo",
        "recent",
        "1.0.0",
        Some("edited description".into()),
        false,
        false,
        server.as_ref(),
    )
    .unwrap();

    // 4. Publish new bytes as `recent@2.0.0`!
    let recent_v2 = pkg_dir("recent", "2.0.0", "# recent v2 new bytes\n");
    buffer_publish_package(
        &acct_a,
        mgr_a.layout(),
        &key,
        &PublishPackageRequest {
            torrent: None,
            filename: None,
            new_meta: false,
            zip: false,
            repo_id: repo_id.clone(),
            peer_id: peer_id.clone(),
            package_dir: recent_v2.path().to_path_buf(),
            custom_cover_png: None,
            description: Some("v2".into()),
            max_chunk_plaintext: 1024 * 1024,
            op_id: Some("op-recent-2".into()),
            replace: false,
            delete_old: false,
            presentation_only_update: false,
        },
        false,
        server.as_ref(),
    )
    .unwrap();

    // 5. Remove `recent@1.0.0` from index (requires confirmation; offline refused!).
    assert!(matches!(
        buffer_remove_from_index(
            &acct_a,
            mgr_a.layout(),
            &peer_id,
            &repo_id,
            &key,
            "org.demo",
            "recent",
            "1.0.0",
            false,
            false,
            false,
            server.as_ref(),
        ),
        Err(SpotManagerError::ConfirmationMismatch { .. })
    ));
    assert!(matches!(
        buffer_remove_from_index(
            &acct_a,
            mgr_a.layout(),
            &peer_id,
            &repo_id,
            &key,
            "org.demo",
            "recent",
            "1.0.0",
            true,
            false,
            true,
            server.as_ref(),
        ),
        Err(SpotManagerError::Publish(_))
    ));
    buffer_remove_from_index(
        &acct_a,
        mgr_a.layout(),
        &peer_id,
        &repo_id,
        &key,
        "org.demo",
        "recent",
        "1.0.0",
        true,
        false,
        false,
        server.as_ref(),
    )
    .unwrap();

    // 6. Physical message deletion is separate, lists ONLY selected publication's messages,
    // and surfaces partial refusal honestly!
    let plan = plan_physical_message_delete(&peer_id, &buf.rows[0]);
    assert_eq!(plan.msg_ids, recent_pub.part_msg_ids);
    server
        .push_fault(FaultRule {
            user_id: Some("u_a".into()),
            op: "delete_messages".into(),
            kind: FaultKind::PartialDeleteRefusal(plan.msg_ids.clone()),
        })
        .unwrap();
    let partial_del =
        execute_physical_message_delete(&acct_a, &plan, true, false, server.as_ref()).unwrap();
    assert!(!partial_del.fully_deleted);
    assert_eq!(partial_del.refused, plan.msg_ids);

    // 7. Second independent profile B with depth=0 STILL finds AND installs untouched `ancient@1.0.0`!
    let w_all_b = scan_history_window(
        &acct_b,
        &peer_id,
        Some(0),
        10,
        false,
        None,
        Some(mgr_b.layout()),
        false,
        server.as_ref(),
    )
    .unwrap();
    let head_b = resolve_head(
        &acct_b,
        &peer_id,
        &repo_id,
        &key,
        Some(mgr_b.layout()),
        None,
        false,
        server.as_ref(),
    )
    .unwrap();
    let buf_b = project_package_buffer(
        "crud-spot",
        &acct_b,
        &peer_id,
        &repo_id,
        &w_all_b,
        Some(&head_b),
        Some(server.as_ref()),
    )
    .unwrap();
    assert!(
        buf_b
            .rows
            .iter()
            .any(|r| r.name.as_deref() == Some("ancient") && r.installable),
        "ancient@1.0.0 outside short window MUST survive all short-window CRUD edits"
    );
    assert!(
        head_b
            .snapshot
            .entries
            .iter()
            .any(|e| e.name == "recent" && e.version == "2.0.0")
    );
    assert!(
        !head_b
            .snapshot
            .entries
            .iter()
            .any(|e| e.name == "recent" && e.version == "1.0.0")
    );

    let cat_b = SpotCatalogClient::open(
        &imported_b.registry_entry,
        dir_b.path(),
        server.clone(),
        false,
        Some(peer_id),
    )
    .unwrap();
    let fetched_ancient = cat_b
        .fetch_package_default("org.demo", "ancient", "1.0.0", None)
        .unwrap();
    assert_eq!(fetched_ancient.content_sha256, ancient_pub.content_sha256);
}
