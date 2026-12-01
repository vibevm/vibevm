//! Full hermetic end-to-end Stage 1 acceptance gate on `MockTelegramServer`
//! (`SPOT14-ACCEPT-MOCK` / S23, `PROP-088#TG-MOCK-FIRST`).

use std::sync::Arc;

use tempfile::TempDir;
use vibe_core::GlobalRegistryConfig;
use vibe_registry::spot::accounts::{AccountManager, LoginPrompt, SpotAccountError};
use vibe_registry::spot::catalog::{
    SpotCatalogClient, materialize_verified_package, scan_history_window,
};
use vibe_registry::spot::manager::{
    DestructiveChatConfirmation, SpotRepoFormAction, SpotRepoLocalPatch, SpotRepoManagerState,
    buffer_publish_package, buffer_remove_from_index, buffer_update_description,
    create_and_enroll_spot_repo, import_spot_repo, list_spot_repos, project_package_buffer,
};
use vibe_registry::spot::peers::{JoinConsentPrompt, resolve_head};
use vibe_registry::spot::publish::{CreateRepoRequest, PublishPackageRequest};
use vibe_registry::spot::transport::{
    MockTelegramServer, PeerKind, PeerRights, TelegramError, TelegramTransport,
};
use vibe_registry::spot::wire::{SpotKey, render_default_cover};

struct ScriptedLogin(&'static str, &'static str, Option<&'static str>);
impl LoginPrompt for ScriptedLogin {
    fn prompt_phone(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some(self.0.into()))
    }
    fn prompt_code(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some(self.1.into()))
    }
    fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(self.2.map(str::to_string))
    }
}

struct AlwaysJoin;
impl JoinConsentPrompt for AlwaysJoin {
    fn confirm_join(
        &mut self,
        _title: &str,
        _kind: PeerKind,
    ) -> Result<bool, vibe_registry::spot::peers::SpotPeerError> {
        Ok(true)
    }
}

fn make_pkg(name: &str, version: &str, text: &str) -> TempDir {
    let dir = TempDir::new().unwrap();
    std::fs::write(
        dir.path().join("vibe.toml"),
        format!(
            "[package]\ngroup = \"org.e2e\"\nname = \"{name}\"\nversion = \"{version}\"\nkind = \"flow\"\ndescription = \"e2e spot pkg\"\n"
        ),
    )
    .unwrap();
    std::fs::create_dir_all(dir.path().join("vibevm/vibespecs")).unwrap();
    std::fs::write(dir.path().join("vibevm/vibespecs/readme.md"), text).unwrap();
    dir
}

#[test]
fn spot_end_to_end() {
    let dir_author = TempDir::new().unwrap();
    let dir_reader = TempDir::new().unwrap();
    let export_dir = TempDir::new().unwrap();
    let install_v1 = TempDir::new().unwrap();
    let cover_dir = TempDir::new().unwrap();

    let reg_author = dir_author.path().join("registry.toml");
    let reg_reader = dir_reader.path().join("registry.toml");
    let access_file = export_dir.path().join("e2e.spot-access.json");
    let custom_cover = cover_dir.path().join("cover.png");
    std::fs::write(&custom_cover, render_default_cover(&["E2E"]).unwrap()).unwrap();

    let server = Arc::new(MockTelegramServer::new());
    server
        .add_user(
            "u_author_1",
            "+1201",
            "AuthorPrimary",
            "1111",
            Some("author-2fa".into()),
        )
        .unwrap();
    server
        .add_user("u_author_2", "+1202", "AuthorSecondary", "2222", None)
        .unwrap();
    server
        .add_user("u_reader", "+1203", "CleanReader", "3333", None)
        .unwrap();

    let mgr_author = AccountManager::from_settings_dir(dir_author.path()).with_keyring(
        std::sync::Arc::new(vibe_registry::spot::accounts::FileMockOsKeyring::new(
            dir_author.path().join("test-keyring.json"),
        )),
    );
    let mgr_reader = AccountManager::from_settings_dir(dir_reader.path()).with_keyring(
        std::sync::Arc::new(vibe_registry::spot::accounts::FileMockOsKeyring::new(
            dir_reader.path().join("test-keyring.json"),
        )),
    );

    // 1. Two accounts on Author; atomic `set_default` moves default without rewriting registry.toml.
    let a1 = mgr_author
        .login_interactive(
            None,
            &mut ScriptedLogin("+1201", "1111", Some("author-2fa")),
            server.as_ref(),
        )
        .unwrap();
    let a2 = mgr_author
        .login_interactive(
            Some("secondary"),
            &mut ScriptedLogin("+1202", "2222", None),
            server.as_ref(),
        )
        .unwrap();
    assert_eq!(a1.alias, "default");
    assert_eq!(a2.alias, "secondary");

    // 2. Create brand-new BasicGroup Spot repo (distinct per-account msg IDs!), enroll & export access!
    let created = create_and_enroll_spot_repo(
        &mgr_author,
        &reg_author,
        &CreateRepoRequest {
            data_endpoint: None,
            alias: "e2e-spot".into(),
            kind: PeerKind::BasicGroup,
            title: "E2E Spot BasicGroup".into(),
            initial_about: "Shared engineering notes.".into(),
            repo_id: Some("e2e-spot-repo".into()),
            op_id: Some("op-e2e-create".into()),
            export_access_to: Some(access_file.clone()),
        },
        None,
        true,
        &mut ScriptedLogin("+1201", "1111", Some("author-2fa")),
        false,
        server.as_ref(),
    )
    .unwrap();
    let peer_id = created.peer.id.clone();
    let repo_id = created.repo_id.clone();
    let key_rec = mgr_author.load_repo_key(&created.key_ref).unwrap();
    let key = SpotKey::from_base64(&key_rec.key_b64.0).unwrap();

    // Flip default to `secondary` and back to `account-1` — registry.toml is untouched!
    let reg_toml_before = std::fs::read_to_string(&reg_author).unwrap();
    mgr_author.set_default("secondary").unwrap();
    assert_eq!(
        mgr_author.resolve_account_for_op(None).unwrap().account_id,
        a2.account_id
    );
    mgr_author.set_default(&a1.account_id).unwrap();
    assert_eq!(
        std::fs::read_to_string(&reg_author).unwrap(),
        reg_toml_before
    );

    // 3. Publish multipart `widget@1.0.0` with custom external cover, push 22 chatter messages,
    // then publish `widget@2.0.0`!
    let pkg_v1 = make_pkg("widget", "1.0.0", "# Widget 1.0.0\n");
    let pub_v1 = buffer_publish_package(
        &a1,
        mgr_author.layout(),
        &key,
        &PublishPackageRequest {
            torrent: None,
            filename: None,
            new_meta: false,
            zip: false,
            repo_id: repo_id.clone(),
            peer_id: peer_id.clone(),
            package_dir: pkg_v1.path().to_path_buf(),
            custom_cover_png: Some(custom_cover),
            description: Some("initial v1".into()),
            max_chunk_plaintext: 128,
            op_id: Some("op-e2e-v1".into()),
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
            .send_text(&a1.session, &peer_id, &format!("chatter line {i}"))
            .unwrap();
    }
    let pkg_v2 = make_pkg("widget", "2.0.0", "# Widget 2.0.0\n");
    buffer_publish_package(
        &a1,
        mgr_author.layout(),
        &key,
        &PublishPackageRequest {
            torrent: None,
            filename: None,
            new_meta: false,
            zip: false,
            repo_id: repo_id.clone(),
            peer_id: peer_id.clone(),
            package_dir: pkg_v2.path().to_path_buf(),
            custom_cover_png: None,
            description: Some("newer v2".into()),
            max_chunk_plaintext: 1024 * 1024,
            op_id: Some("op-e2e-v2".into()),
            replace: false,
            delete_old: false,
            presentation_only_update: false,
        },
        false,
        server.as_ref(),
    )
    .unwrap();

    // 4. Clean second profile imports access file (interactive login + join consent), sees
    // default depth=20 window (v2 visible, v1 outside window), yet installs v1.0.0 directly!
    server
        .add_member_with_rights(&peer_id, "u_reader", PeerRights::reader_only())
        .unwrap();
    import_spot_repo(
        &mgr_reader,
        &reg_reader,
        "e2e-spot",
        &access_file,
        None,
        true,
        &mut ScriptedLogin("+1203", "3333", None),
        &mut AlwaysJoin,
        false,
        server.as_ref(),
    )
    .unwrap();
    let reader = mgr_reader.resolve_account_for_op(None).unwrap();
    let reader_cfg = GlobalRegistryConfig::load_from(&reg_reader).unwrap();

    // Default depth=20 scan sees v2.0.0 only, NOT v1.0.0!
    let w20 = scan_history_window(
        &reader,
        &peer_id,
        None,
        10,
        false,
        None,
        Some(mgr_reader.layout()),
        false,
        server.as_ref(),
    )
    .unwrap();
    let head_r = resolve_head(
        &reader,
        &peer_id,
        &repo_id,
        &key,
        Some(mgr_reader.layout()),
        None,
        false,
        server.as_ref(),
    )
    .unwrap();
    let proj_20 = project_package_buffer(
        "e2e-spot",
        &reader,
        &peer_id,
        &repo_id,
        &w20,
        Some(&head_r),
        Some(server.as_ref()),
    )
    .unwrap();
    assert_eq!(proj_20.scanned_message_count, 20);
    assert!(
        proj_20
            .rows
            .iter()
            .any(|r| r.version.as_deref() == Some("2.0.0"))
    );
    assert!(
        proj_20
            .rows
            .iter()
            .all(|r| r.version.as_deref() != Some("1.0.0"))
    );

    // Install v1.0.0 OUTSIDE the 20-message window, verify exact content_sha256, and verify offline replay!
    let cat_r = SpotCatalogClient::open(
        &reader_cfg.registries[0],
        dir_reader.path(),
        server.clone(),
        false,
        Some(peer_id.clone()),
    )
    .unwrap();
    let fetched_v1 = cat_r
        .fetch_package_default("org.e2e", "widget", "1.0.0", None)
        .unwrap();
    assert_eq!(fetched_v1.content_sha256, pub_v1.content_sha256);
    let mat = materialize_verified_package(&fetched_v1, install_v1.path()).unwrap();
    assert_eq!(mat.content_sha256, pub_v1.content_sha256);

    let calls_before_off = server.recorded_calls().unwrap().len();
    let cat_r_off = SpotCatalogClient::open(
        &reader_cfg.registries[0],
        dir_reader.path(),
        server.clone(),
        true,
        Some(peer_id.clone()),
    )
    .unwrap();
    let off_replay = cat_r_off
        .fetch_package_default("org.e2e", "widget", "1.0.0", Some(&fetched_v1.lock_record))
        .unwrap();
    assert!(off_replay.from_cache);
    assert_eq!(server.recorded_calls().unwrap().len(), calls_before_off);

    // 5. Short-window CRUD on Author: update v2 description, then remove v2 from index;
    // switch Reader depth=0 via TUI/CLI parity and verify v1.0.0 survived intact!
    buffer_update_description(
        &a1,
        mgr_author.layout(),
        &peer_id,
        &repo_id,
        &key,
        "org.e2e",
        "widget",
        "2.0.0",
        Some("v2 updated".into()),
        false,
        false,
        server.as_ref(),
    )
    .unwrap();
    buffer_remove_from_index(
        &a1,
        mgr_author.layout(),
        &peer_id,
        &repo_id,
        &key,
        "org.e2e",
        "widget",
        "2.0.0",
        true,
        false,
        false,
        server.as_ref(),
    )
    .unwrap();

    let mut tui_r = SpotRepoManagerState::load(reg_reader.clone(), false).unwrap();
    tui_r
        .apply_action(
            SpotRepoFormAction::UpdateLocal(SpotRepoLocalPatch {
                depth: Some(Some(0)),
                ..Default::default()
            }),
            None,
            None,
        )
        .unwrap();
    assert_eq!(list_spot_repos(&reg_reader).unwrap()[0].depth, Some(0));

    let w_all = scan_history_window(
        &reader,
        &peer_id,
        Some(0),
        10,
        false,
        None,
        Some(mgr_reader.layout()),
        false,
        server.as_ref(),
    )
    .unwrap();
    let head_r2 = resolve_head(
        &reader,
        &peer_id,
        &repo_id,
        &key,
        Some(mgr_reader.layout()),
        None,
        false,
        server.as_ref(),
    )
    .unwrap();
    let proj_all = project_package_buffer(
        "e2e-spot",
        &reader,
        &peer_id,
        &repo_id,
        &w_all,
        Some(&head_r2),
        Some(server.as_ref()),
    )
    .unwrap();
    assert!(
        proj_all
            .rows
            .iter()
            .any(|r| r.version.as_deref() == Some("1.0.0") && r.installable)
    );
    assert!(
        proj_all
            .rows
            .iter()
            .all(|r| !(r.version.as_deref() == Some("2.0.0") && r.installable))
    );

    // 6. Reader forgets locally (0 Telegram calls); Author disables Spot pointer (posts & bio intact),
    // then performs separately confirmed destructive delete of the remote chat!
    let calls_before_forget = server.recorded_calls().unwrap().len();
    tui_r
        .apply_action(SpotRepoFormAction::ForgetLocal, None, None)
        .unwrap();
    assert_eq!(server.recorded_calls().unwrap().len(), calls_before_forget);

    let mut tui_a = SpotRepoManagerState::load(reg_author, false).unwrap();
    tui_a
        .apply_action(
            SpotRepoFormAction::DisableSpotPointer {
                peer_id: peer_id.clone(),
            },
            Some(&a1),
            Some(server.as_ref()),
        )
        .unwrap();
    assert_eq!(
        server.get_peer_info(&a1.session, &peer_id).unwrap().about,
        "Shared engineering notes."
    );

    tui_a
        .apply_action(
            SpotRepoFormAction::DeleteRemoteChat {
                peer_id: peer_id.clone(),
                confirmation: DestructiveChatConfirmation {
                    target_peer_id: peer_id.clone(),
                    acknowledged_consequences: true,
                },
            },
            Some(&a1),
            Some(server.as_ref()),
        )
        .unwrap();
    assert!(matches!(
        server.get_peer_info(&a1.session, &peer_id),
        Err(TelegramError::NotFound)
    ));
}
